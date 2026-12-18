//! Live microphone-to-output monitoring ("Monitor Mode"), toggled from the tray.
//! Disabled by default on startup; feedback prevention is left to the user.

use crate::audio_toolkit::audio::output_device_name;
use crate::audio_toolkit::constants;
use crate::managers::audio::AudioRecordingManager;
use crate::settings;
use log::{debug, error, warn};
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
    tx: mpsc::SyncSender<Vec<f32>>,
    stop: Arc<AtomicBool>,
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

pub fn push_frame(samples: &[f32]) {
    if !MONITOR_ENABLED.load(Ordering::Acquire) || samples.is_empty() {
        return;
    }
    let Ok(guard) = MONITOR_STATE.try_lock() else {
        return;
    };
    if let Some(handle) = guard.as_ref() {
        let _ = handle.tx.try_send(samples.to_vec());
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

    let selected_device = settings::get_settings(app).selected_output_device;
    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(CHANNEL_CAPACITY);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);

    *guard = Some(MonitorHandle { tx, stop });
    MONITOR_ENABLED.store(true, Ordering::Release);
    debug!("Monitor mode enabled");
    drop(guard);
    if let Some(rm) = app.try_state::<Arc<AudioRecordingManager>>() {
        rm.remove_mute();
    }

    thread::spawn(move || {
        if let Err(err) = run_monitor_thread(selected_device, rx, stop_thread.clone()) {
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
    selected_device: Option<String>,
    rx: mpsc::Receiver<Vec<f32>>,
    stop: Arc<AtomicBool>,
) -> Result<(), Box<dyn std::error::Error>> {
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
