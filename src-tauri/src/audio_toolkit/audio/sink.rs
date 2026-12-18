use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};

use handy_recorder::{AudioChunk, Sink};

use crate::audio_toolkit::{
    audio::AudioVisualiser,
    constants,
    vad::{VadFrame, VoiceActivityDetector},
};

/// How 16 kHz mono frames should be filtered for one recording session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VadPolicy {
    /// Bypass VAD and forward every frame.
    Disabled,
    /// Current offline-tuned VAD profile.
    Offline,
    /// VAD profile with a longer post-speech tail for streaming-capable models.
    Streaming,
}

/// A single VAD engine plus the two hangover-tail lengths its smoothing wrapper
/// should use. The offline and streaming policies are never active
/// concurrently, so one detector is reconfigured per recording rather than
/// kept as two resident engines.
pub struct CaptureVad {
    detector: Box<dyn VoiceActivityDetector>,
    offline_hangover_frames: usize,
    streaming_hangover_frames: usize,
}

impl CaptureVad {
    pub fn new(
        detector: Box<dyn VoiceActivityDetector>,
        offline_hangover_frames: usize,
        streaming_hangover_frames: usize,
    ) -> Self {
        assert!(
            detector.frame_samples() > 0,
            "VAD frame size must be non-zero"
        );
        Self {
            detector,
            offline_hangover_frames,
            streaming_hangover_frames,
        }
    }

    /// Samples per detector frame; the recorder delivers chunks of this size.
    pub fn frame_samples(&self) -> usize {
        self.detector.frame_samples()
    }

    /// Post-speech hangover tail (in detector frames) for the given policy.
    /// `Disabled` never reaches the detector, so it maps to the offline value.
    fn hangover_for(&self, policy: VadPolicy) -> usize {
        match policy {
            VadPolicy::Streaming => self.streaming_hangover_frames,
            VadPolicy::Offline | VadPolicy::Disabled => self.offline_hangover_frames,
        }
    }
}

/// Receives spectrum levels for the recording overlay.
pub type LevelCallback = Arc<dyn Fn(Vec<f32>) + Send + Sync + 'static>;
/// Receives RMS level in dBFS (-120.0..=0.0) for the live microphone meter.
pub type MicLevelCallback = Arc<dyn Fn(f32) + Send + Sync + 'static>;
/// Receives each 16 kHz mono frame that passes the recording's VAD policy, in
/// order. Used to feed live streaming transcription as audio arrives.
pub type AudioFrameCallback = Arc<dyn Fn(&[f32]) + Send + Sync + 'static>;

/// Computes the RMS level of a 16 kHz mono frame in dBFS (`-120.0..=0.0`).
pub fn frame_rms_db(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -120.0;
    }
    let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
    let rms = (sum_sq / samples.len() as f32).sqrt();
    if rms > 1e-6 {
        (20.0 * rms.log10()).clamp(-120.0, 0.0)
    } else {
        -120.0
    }
}

/// What a finished recording hands back.
pub struct CapturedAudio {
    /// 16 kHz mono samples that passed the VAD policy.
    pub samples: Vec<f32>,
    /// True if at least one emitted frame was actually voiced (not solely VAD
    /// hangover). Always true when `VadPolicy::Disabled` emitted samples.
    pub has_voiced: bool,
    /// Every sample received (pre-VAD) was exactly zero, e.g. a muted mic.
    /// False when no audio arrived at all.
    pub input_silent: bool,
    /// The detector the recording borrowed, for the next one.
    pub vad: CaptureVad,
}

#[derive(Default)]
struct SampleBufferInner {
    samples: Vec<f32>,
    has_voiced: bool,
}

/// Thread-safe, drainable sample buffer shared between [`CaptureSink`] and the
/// audio manager so mid-recording partial sends can take accumulated audio
/// without stopping the microphone stream.
#[derive(Clone, Default)]
pub struct SampleBuffer(Arc<Mutex<SampleBufferInner>>);

impl SampleBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, frame: &[f32], is_voiced: bool) {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.samples.extend_from_slice(frame);
        if is_voiced {
            guard.has_voiced = true;
        }
    }

    pub fn mark_voiced(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).has_voiced = true;
    }

    pub fn drain(&self) -> Vec<f32> {
        self.drain_with_voiced().0
    }

    pub fn drain_with_voiced(&self) -> (Vec<f32>, bool) {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let samples = std::mem::take(&mut guard.samples);
        let has_voiced = std::mem::take(&mut guard.has_voiced);
        (samples, has_voiced)
    }
}

/// One recording's consumer of 16 kHz mono audio from handy-recorder. Runs on
/// the recorder's delivery thread, never the real-time audio thread, so it
/// can run VAD inline. Chunks are exactly one VAD frame long.
pub struct CaptureSink {
    vad: CaptureVad,
    policy: VadPolicy,
    visualizer: AudioVisualiser,
    on_levels: LevelCallback,
    on_audio: AudioFrameCallback,
    on_mic_level: Option<MicLevelCallback>,
    zero_frame: Vec<f32>,
    paused: Arc<AtomicBool>,
    /// Signalled on the first chunk: the device is delivering audio. Silence
    /// counts; readiness is not speech.
    ready: Option<mpsc::Sender<()>>,
    samples: SampleBuffer,
    paused_samples: SampleBuffer,
    heard_sound: bool,
    gain_buffer: Vec<f32>,
}

/// Spectrum window at 16 kHz: 32 ms, near the overlay's ~30 Hz refresh.
const VISUALIZER_WINDOW: usize = 512;
const VISUALIZER_BUCKETS: usize = 16;

impl CaptureSink {
    /// A sink for one recording. Resets the detector and applies the policy's
    /// hangover tail, so no state carries over from the previous recording.
    pub fn new(
        mut vad: CaptureVad,
        policy: VadPolicy,
        on_levels: LevelCallback,
        on_audio: AudioFrameCallback,
        ready: mpsc::Sender<()>,
    ) -> Self {
        if policy != VadPolicy::Disabled {
            let hangover = vad.hangover_for(policy);
            vad.detector.set_hangover_frames(hangover);
            vad.detector.reset();
        }
        let frame_samples = vad.frame_samples();
        Self {
            vad,
            policy,
            visualizer: AudioVisualiser::new(
                constants::WHISPER_SAMPLE_RATE,
                VISUALIZER_WINDOW,
                VISUALIZER_BUCKETS,
                400.0,
                4000.0,
            ),
            on_levels,
            on_audio,
            on_mic_level: None,
            zero_frame: vec![0.0; frame_samples],
            paused: Arc::new(AtomicBool::new(false)),
            ready: Some(ready),
            samples: SampleBuffer::new(),
            paused_samples: SampleBuffer::new(),
            heard_sound: false,
            gain_buffer: Vec::with_capacity(frame_samples),
        }
    }

    /// Configures an optional callback receiving each frame's RMS level in dBFS.
    pub fn with_mic_level(mut self, on_mic_level: MicLevelCallback) -> Self {
        self.on_mic_level = Some(on_mic_level);
        self
    }

    /// Shares an external pause flag so capture can be paused/resumed mid-recording.
    pub fn with_paused(mut self, paused: Arc<AtomicBool>) -> Self {
        self.paused = paused;
        self
    }

    /// Returns a clone of the shared drainable sample buffer for mid-recording
    /// partial sends.
    pub fn sample_buffer(&self) -> SampleBuffer {
        self.samples.clone()
    }

    /// Returns a clone of the shared drainable sample buffer for audio captured
    /// while recording is paused.
    pub fn paused_sample_buffer(&self) -> SampleBuffer {
        self.paused_samples.clone()
    }

    /// The detector, from a sink that never recorded (its start failed).
    pub fn into_vad(self) -> CaptureVad {
        self.vad
    }

    /// Hands back the recording and the detector. Logs what VAD still held
    /// back when the recording stopped.
    pub fn finish(self) -> CapturedAudio {
        // Diagnostic for audio still withheld when capture stopped; it is not
        // conclusive in either direction.
        if self.policy != VadPolicy::Disabled {
            if let Some(report) = self.vad.detector.tail_report() {
                log::debug!(
                    "VAD at stop: withheld tail {} frames (~{}ms, {} voiced), in_speech={}, onset_counter={}, hangover_counter={}",
                    report.withheld_frames,
                    report.withheld_frames * self.vad.frame_samples() * 1000
                        / constants::WHISPER_SAMPLE_RATE as usize,
                    report.withheld_voiced_frames,
                    report.in_speech,
                    report.onset_counter,
                    report.hangover_counter
                );
            }
        }
        let (samples, has_voiced) = self.samples.drain_with_voiced();
        CapturedAudio {
            samples,
            has_voiced,
            // `ready` is spent on the first chunk, so `None` means audio came.
            input_silent: self.ready.is_none() && !self.heard_sound,
            vad: self.vad,
        }
    }

    fn emit(
        samples: &SampleBuffer,
        on_audio: &AudioFrameCallback,
        frame: &[f32],
        is_voiced: bool,
    ) {
        samples.push(frame, is_voiced);
        on_audio(frame);
    }

    fn process_vad_fields(
        vad: &mut CaptureVad,
        policy: VadPolicy,
        samples: &SampleBuffer,
        on_audio: &AudioFrameCallback,
        full_frame: &[f32],
        valid_len: usize,
    ) {
        if policy == VadPolicy::Disabled {
            Self::emit(samples, on_audio, &full_frame[..valid_len], true);
            return;
        }

        // The detector needs whole frames, so the final chunk goes in with its
        // zero padding; at most one frame of silence reaches the recording.
        match vad
            .detector
            .push_frame(full_frame)
            .unwrap_or(VadFrame::Speech(full_frame))
        {
            VadFrame::Speech(frame) => {
                Self::emit(samples, on_audio, frame, false);
                if vad.detector.is_last_frame_voiced() {
                    samples.mark_voiced();
                }
            }
            VadFrame::Noise => {}
        }
    }

    #[allow(dead_code)]
    fn process_vad_frame(&mut self, full_frame: &[f32], valid_len: usize) {
        Self::process_vad_fields(
            &mut self.vad,
            self.policy,
            &self.samples,
            &self.on_audio,
            full_frame,
            valid_len,
        );
    }
}

impl Sink for CaptureSink {
    fn process_chunk(&mut self, chunk: AudioChunk<'_>) {
        if let Some(ready) = self.ready.take() {
            let _ = ready.send(());
        }
        if !self.heard_sound && !chunk.is_digital_silence() {
            self.heard_sound = true;
        }

        if self.paused.load(Ordering::Acquire) {
            if self.policy != VadPolicy::Disabled {
                let _ = self.vad.detector.push_frame(&self.zero_frame);
            }
            let real = &chunk.samples[..chunk.valid_frames];
            self.paused_samples.push(real, true);
            return;
        }

        // Mono by construction: the recorder mixes down or picks one channel.
        let gain = crate::audio_monitor::mic_input_gain_linear();
        let (full_frame, real): (&[f32], &[f32]) = if (gain - 1.0).abs() > 1e-4 {
            self.gain_buffer.clear();
            self.gain_buffer.resize(chunk.samples.len(), 0.0);
            for (dst, &src) in self
                .gain_buffer
                .iter_mut()
                .zip(chunk.samples.iter())
                .take(chunk.valid_frames)
            {
                *dst = (src * gain).clamp(-1.0, 1.0);
            }
            (&self.gain_buffer, &self.gain_buffer[..chunk.valid_frames])
        } else {
            (chunk.samples, &chunk.samples[..chunk.valid_frames])
        };
        crate::audio_monitor::push_frame(real);
        if let Some(levels) = self.visualizer.feed(real) {
            (self.on_levels)(levels);
        }
        if let Some(cb) = &self.on_mic_level {
            cb(frame_rms_db(real));
        }

        Self::process_vad_fields(
            &mut self.vad,
            self.policy,
            &self.samples,
            &self.on_audio,
            full_frame,
            chunk.valid_frames,
        );
    }
}

#[cfg(test)]
mod tests;
