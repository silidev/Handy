//! Live microphone-to-output monitoring ("Monitor Mode"), toggled from the tray.
//! Disabled by default on startup; feedback prevention is left to the user.

use crate::audio_toolkit::audio::output_device_name;
use crate::audio_toolkit::constants;
use crate::settings;
use log::{debug, error, warn};
use rodio::cpal::traits::HostTrait;
use rodio::{ChannelCount, DeviceSinkBuilder, Sample, SampleRate, Source};
use std::collections::VecDeque;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::AppHandle;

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
        Some(self.buffer.pop_front().unwrap_or(0.0))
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
