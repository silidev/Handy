//! Live microphone-to-output monitoring ("Monitor Mode"), toggled from the volume popup.
//! Disabled by default on startup; feedback prevention is left to the user.

use crate::audio_toolkit::audio::output_device_name;
use crate::audio_toolkit::constants;
use crate::managers::audio::AudioRecordingManager;
use crate::settings;
use handy_recorder::{AudioChunk, Channels, Recorder, RecorderConfig, Sink};
use log::{debug, error, info, warn};
use rodio::cpal::traits::HostTrait;
use rodio::{ChannelCount, DeviceSinkBuilder, Sample, SampleRate, Source};
use std::collections::VecDeque;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub const MIN_MIC_INPUT_GAIN_DB: f32 = 0.0;
pub const MAX_MIC_INPUT_GAIN_DB: f32 = 24.0;
pub const MIN_MONITOR_VOLUME_DB: f32 = -24.0;
pub const MAX_MONITOR_VOLUME_DB: f32 = 24.0;

static MIC_INPUT_GAIN_LINEAR: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
static MONITOR_GAIN_LINEAR: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

pub fn db_to_linear(db: f32) -> f32 {
    if !db.is_finite() {
        return 1.0;
    }
    10.0_f32.powf(db / 20.0)
}

pub fn clamp_mic_input_gain_db(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    db.clamp(MIN_MIC_INPUT_GAIN_DB, MAX_MIC_INPUT_GAIN_DB)
}

pub fn clamp_monitor_volume_db(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    db.clamp(MIN_MONITOR_VOLUME_DB, MAX_MONITOR_VOLUME_DB)
}

pub fn set_mic_input_gain_db(db: f32) -> f32 {
    let clamped = clamp_mic_input_gain_db(db);
    MIC_INPUT_GAIN_LINEAR.store(db_to_linear(clamped).to_bits(), Ordering::Release);
    clamped
}

pub fn set_monitor_volume_db(db: f32) -> f32 {
    let clamped = clamp_monitor_volume_db(db);
    MONITOR_GAIN_LINEAR.store(db_to_linear(clamped).to_bits(), Ordering::Release);
    clamped
}

pub fn mic_input_gain_linear() -> f32 {
    f32::from_bits(MIC_INPUT_GAIN_LINEAR.load(Ordering::Acquire))
}

pub fn monitor_gain_linear() -> f32 {
    f32::from_bits(MONITOR_GAIN_LINEAR.load(Ordering::Acquire))
}

pub fn init_gains_from_settings(app: &AppHandle) {
    let s = settings::get_settings(app);
    set_mic_input_gain_db(s.mic_input_gain_db);
    set_monitor_volume_db(s.monitor_volume_db);
}

const CHANNEL_CAPACITY: usize = 32;
const MAX_BUFFER_SAMPLES: usize = (constants::WHISPER_SAMPLE_RATE as usize) / 5; // 200 ms
const MONITOR_CHANNELS: ChannelCount = match NonZero::new(1u16) {
    Some(v) => v,
    None => unreachable!(),
};
const MONITOR_SAMPLE_RATE: SampleRate = match NonZero::new(constants::WHISPER_SAMPLE_RATE) {
    Some(v) => v,
    None => unreachable!(),
};

static MONITOR_ENABLED: AtomicBool = AtomicBool::new(false);
static MONITOR_STATE: Mutex<Option<MonitorHandle>> = Mutex::new(None);

struct MonitorHandle {
    stop: Arc<AtomicBool>,
}

struct MonitorCaptureSink {
    tx: mpsc::SyncSender<Vec<f32>>,
    gain_buffer: Vec<f32>,
}

impl Sink for MonitorCaptureSink {
    fn process_chunk(&mut self, chunk: AudioChunk<'_>) {
        if chunk.valid_frames == 0 {
            return;
        }
        let raw = &chunk.samples[..chunk.valid_frames];
        let gain = mic_input_gain_linear();
        let frame = if (gain - 1.0).abs() > 1e-4 {
            self.gain_buffer.clear();
            self.gain_buffer.extend(raw.iter().map(|&s| (s * gain).clamp(-1.0, 1.0)));
            self.gain_buffer.clone()
        } else {
            raw.to_vec()
        };
        let _ = self.tx.try_send(frame);
    }
}

fn resolve_monitor_input_device(selected_microphone: Option<&str>) -> Option<String> {
    let name = selected_microphone?.trim();
    if name.is_empty() || name == "Default" {
        return None;
    }
    match handy_recorder::list_input_devices() {
        Ok(devices) => devices.into_iter().find(|d| d.name == name).map(|d| d.id),
        Err(e) => {
            warn!("Failed to list input devices for monitor mode: {e}");
            None
        }
    }
}

pub fn ensure_system_mic_max_volume(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    {
        let device_id =
            resolve_monitor_input_device(settings::get_settings(app).selected_microphone.as_deref());
        unsafe {
            use windows::core::PCWSTR;
            use windows::Win32::{
                Media::Audio::{
                    eCapture, eMultimedia, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
                    MMDeviceEnumerator,
                },
                System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
            };

            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(all_devices): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };

            let device = device_id
                .as_deref()
                .and_then(|id| {
                    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
                    all_devices.GetDevice(PCWSTR(wide.as_ptr())).ok()
                })
                .or_else(|| all_devices.GetDefaultAudioEndpoint(eCapture, eMultimedia).ok());

            let Some(device) = device else {
                return;
            };
            let Ok(volume) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
                return;
            };

            if let Ok(muted) = volume.GetMute() {
                if muted.as_bool() {
                    if let Err(e) = volume.SetMute(false, std::ptr::null()) {
                        warn!("Failed to unmute system microphone: {e}");
                    } else {
                        info!("Unmuted system microphone because mic input gain > 0 dB");
                    }
                }
            }

            if let Ok(level) = volume.GetMasterVolumeLevelScalar() {
                if level < 0.999 {
                    if let Err(e) = volume.SetMasterVolumeLevelScalar(1.0, std::ptr::null()) {
                        warn!("Failed to set system microphone volume to 100%: {e}");
                    } else {
                        info!(
                            "Set system microphone volume from {:.0}% to 100% (mic gain > 0 dB)",
                            level * 100.0
                        );
                    }
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
}

struct LiveMonitorSource {
    rx: mpsc::Receiver<Vec<f32>>,
    buffer: VecDeque<f32>,
    stop: Arc<AtomicBool>,
}

impl Iterator for LiveMonitorSource {
    type Item = Sample;

    fn next(&mut self) -> Option<Self::Item> {
        if self.stop.load(Ordering::Acquire) {
            return None;
        }
        while let Ok(frame) = self.rx.try_recv() {
            self.buffer.extend(frame);
            if self.buffer.len() > MAX_BUFFER_SAMPLES {
                let drop_count = self.buffer.len() - MAX_BUFFER_SAMPLES;
                self.buffer.drain(..drop_count);
            }
        }
        let sample = self.buffer.pop_front().unwrap_or(0.0);
        let gain = monitor_gain_linear();
        Some((sample * gain).clamp(-1.0, 1.0))
    }
}

impl Source for LiveMonitorSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        MONITOR_CHANNELS
    }

    fn sample_rate(&self) -> SampleRate {
        MONITOR_SAMPLE_RATE
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub fn is_enabled() -> bool {
    MONITOR_ENABLED.load(Ordering::Acquire)
}

pub fn restart_if_enabled(app: &AppHandle) {
    if is_enabled() {
        set_enabled(app, false);
        set_enabled(app, true);
    }
}

pub fn set_enabled(app: &AppHandle, enabled: bool) {
    let mut guard = MONITOR_STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !enabled {
        MONITOR_ENABLED.store(false, Ordering::Release);
        if let Some(handle) = guard.take() {
            handle.stop.store(true, Ordering::Release);
        }
        debug!("Monitor mode disabled");
        drop(guard);
        if let Some(rm) = app.try_state::<Arc<AudioRecordingManager>>() {
            if rm.is_recording() {
                rm.apply_mute();
            }
        }
        return;
    }

    if guard.is_some() {
        MONITOR_ENABLED.store(true, Ordering::Release);
        return;
    }

    let s = settings::get_settings(app);
    let selected_microphone = s.selected_microphone;
    let selected_channel = s.selected_channel;
    let airpods_mode = s.airpods_mode;
    let selected_device = s.selected_output_device;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);

    *guard = Some(MonitorHandle { stop });
    MONITOR_ENABLED.store(true, Ordering::Release);
    debug!("Monitor mode enabled");
    drop(guard);
    if let Some(rm) = app.try_state::<Arc<AudioRecordingManager>>() {
        rm.remove_mute();
    }

    thread::spawn(move || {
        if let Err(err) = run_monitor_thread(
            selected_microphone,
            selected_channel,
            airpods_mode,
            selected_device,
            stop_thread.clone(),
        ) {
            error!("Monitor mode playback failed: {err}");
            stop_thread.store(true, Ordering::Release);
            MONITOR_ENABLED.store(false, Ordering::Release);
            let mut g = MONITOR_STATE.lock().unwrap_or_else(|e| e.into_inner());
            if g.as_ref().is_some_and(|h| Arc::ptr_eq(&h.stop, &stop_thread)) {
                *g = None;
            }
        }
    });
}

fn run_monitor_thread(
    selected_microphone: Option<String>,
    selected_channel: Option<u16>,
    airpods_mode: bool,
    selected_device: Option<String>,
    stop: Arc<AtomicBool>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(CHANNEL_CAPACITY);
    let input_device = resolve_monitor_input_device(selected_microphone.as_deref());
    let make_config = |channels: Channels| RecorderConfig {
        device: input_device.clone(),
        channels,
        frames_per_chunk: Some(512),
        take_headset: airpods_mode,
        ..RecorderConfig::speech()
    };

    let recorder = match Recorder::<MonitorCaptureSink>::open(make_config(
        selected_channel.map_or(Channels::MixToMono, Channels::Only),
    )) {
        Ok(r) => r,
        Err(err) if selected_channel.is_some() => {
            warn!("Monitor recorder failed on selected channel ({err}), falling back to mono mix");
            Recorder::<MonitorCaptureSink>::open(make_config(Channels::MixToMono))?
        }
        Err(err) => return Err(Box::new(err)),
    };

    recorder.start(MonitorCaptureSink {
        tx,
        gain_buffer: Vec::with_capacity(512),
    })?;

    let sink_builder = match selected_device.as_deref() {
        Some(name) if name != "Default" => {
            let host = crate::audio_toolkit::get_cpal_host();
            let found = host
                .output_devices()?
                .find(|d| output_device_name(d).as_deref() == Some(name));
            match found {
                Some(device) => DeviceSinkBuilder::from_device(device)?,
                None => {
                    warn!("Monitor device '{name}' not found, using default device");
                    DeviceSinkBuilder::from_default_device()?
                }
            }
        }
        _ => DeviceSinkBuilder::from_default_device()?,
    };

    let device_sink = sink_builder
        .with_buffer_size(rodio::cpal::BufferSize::Default)
        .open_stream()?;
    device_sink.mixer().add(LiveMonitorSource {
        rx,
        buffer: VecDeque::with_capacity(MAX_BUFFER_SAMPLES),
        stop: Arc::clone(&stop),
    });

    while !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(50));
    }
    let _ = recorder.stop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_to_linear_expected_values() {
        assert!((db_to_linear(0.0) - 1.0).abs() < 1e-5);
        assert!((db_to_linear(6.0206) - 2.0).abs() < 1e-3);
        assert!((db_to_linear(-6.0206) - 0.5).abs() < 1e-3);
        assert!((db_to_linear(20.0) - 10.0).abs() < 1e-4);
    }

    #[test]
    fn gain_clamping_respects_bounds() {
        assert_eq!(clamp_mic_input_gain_db(-5.0), 0.0);
        assert_eq!(clamp_mic_input_gain_db(40.0), 24.0);
        assert_eq!(clamp_monitor_volume_db(-40.0), -24.0);
        assert_eq!(clamp_monitor_volume_db(40.0), 24.0);
    }
}
