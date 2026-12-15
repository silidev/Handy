use crate::actions::{complete_unless_cancelled, process_transcription_output};
use crate::clipboard::PasteOptions;
use crate::managers::audio::AudioRecordingManager;
use crate::managers::history::HistoryManager;
use crate::managers::transcription::{LiveFlushHandle, Transcription, TranscriptionManager};
use crate::notices::{self, Notice, NoticeCode, NoticeSource};
use crate::utils;
use log::{debug, error};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;
use tokio::sync::{mpsc as tokio_mpsc, oneshot};

/// Emitted whenever the number of queued/in-flight mid-recording partial
/// transcriptions changes, so the overlay can show a subtle activity indicator.
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct PartialSendStateEvent {
    pub pending: u32,
}

struct PartialJob {
    app: AppHandle,
    samples: Vec<f32>,
    live_rx: Option<LiveFlushHandle>,
    post_process: bool,
    cancel_generation: u64,
}

enum QueueItem {
    Partial(PartialJob),
    Barrier(oneshot::Sender<()>),
}

static QUEUE: OnceLock<tokio_mpsc::UnboundedSender<QueueItem>> = OnceLock::new();
static PENDING_PARTIALS: AtomicU32 = AtomicU32::new(0);
static WAV_SEQUENCE: AtomicU64 = AtomicU64::new(1);

fn emit_pending_state(app: &AppHandle, pending: u32) {
    let _ = PartialSendStateEvent { pending }.emit(app);
}

struct PendingGuard(AppHandle);

impl Drop for PendingGuard {
    fn drop(&mut self) {
        let prev = PENDING_PARTIALS
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |v| {
                Some(v.saturating_sub(1))
            })
            .unwrap_or(0);
        emit_pending_state(&self.0, prev.saturating_sub(1));
    }
}

/// Generates a unique WAV filename for a partial segment so two segments
/// triggered within the same second never overwrite each other.
fn partial_wav_filename(timestamp_secs: i64) -> String {
    let seq = WAV_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("handy-partial-{timestamp_secs}-{seq}.wav")
}

fn queue_sender() -> &'static tokio_mpsc::UnboundedSender<QueueItem> {
    QUEUE.get_or_init(|| {
        let (tx, mut rx) = tokio_mpsc::unbounded_channel::<QueueItem>();
        tauri::async_runtime::spawn(async move {
            while let Some(item) = rx.recv().await {
                match item {
                    QueueItem::Partial(job) => process_partial_job(job).await,
                    QueueItem::Barrier(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        tx
    })
}

/// Returns `true` if any mid-recording partial transcription is currently
/// queued or running.
pub fn has_pending_partials() -> bool {
    PENDING_PARTIALS.load(Ordering::SeqCst) > 0
}

/// Resets the pending partial indicator (e.g. when a new recording starts or
/// when a recording is cancelled).
pub fn reset_pending_indicator(app: &AppHandle) {
    PENDING_PARTIALS.store(0, Ordering::SeqCst);
    emit_pending_state(app, 0);
}

/// Flushes audio accumulated so far in the active recording and enqueues it
/// for FIFO background transcription and pasting while recording continues.
/// Returns `true` if a non-empty segment was queued.
pub fn trigger_partial_send(app: &AppHandle) -> bool {
    let rm = app.state::<Arc<AudioRecordingManager>>();
    let Some((binding_id, samples)) = rm.flush_recording() else {
        debug!("Partial send ignored: not recording or no new audio");
        return false;
    };

    let tm = app.state::<Arc<TranscriptionManager>>();
    let live_rx = tm.enqueue_live_flush(samples.len());
    let post_process = binding_id == "transcribe_with_post_process";
    let cancel_generation = rm.cancel_generation();

    let pending = PENDING_PARTIALS.fetch_add(1, Ordering::SeqCst) + 1;
    emit_pending_state(app, pending);

    let job = PartialJob {
        app: app.clone(),
        samples,
        live_rx,
        post_process,
        cancel_generation,
    };
    if queue_sender().send(QueueItem::Partial(job)).is_err() {
        error!("Partial send queue closed unexpectedly");
        let prev = PENDING_PARTIALS
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |v| {
                Some(v.saturating_sub(1))
            })
            .unwrap_or(0);
        emit_pending_state(app, prev.saturating_sub(1));
        return false;
    }

    true
}

/// Waits until all partial sends queued before this call have finished
/// transcribing and pasting, preserving strict text order before the final stop.
pub async fn wait_for_pending_partials() {
    let Some(tx) = QUEUE.get() else {
        return;
    };
    let (done_tx, done_rx) = oneshot::channel();
    if tx.send(QueueItem::Barrier(done_tx)).is_ok() {
        let _ = done_rx.await;
    }
}

async fn process_partial_job(job: PartialJob) {
    let PartialJob {
        app,
        samples,
        live_rx,
        post_process,
        cancel_generation,
    } = job;
    let _guard = PendingGuard(app.clone());

    let rm = app.state::<Arc<AudioRecordingManager>>();
    if rm.was_cancelled_since(cancel_generation) {
        debug!("Partial send skipped: recording cancelled before transcription");
        return;
    }

    let tm = Arc::clone(&app.state::<Arc<TranscriptionManager>>());
    let hm = Arc::clone(&app.state::<Arc<HistoryManager>>());

    let sample_count = samples.len();
    let file_name = partial_wav_filename(chrono::Utc::now().timestamp());
    let wav_path = hm.recordings_dir().join(&file_name);
    let wav_path_for_verify = wav_path.clone();
    let samples_for_wav = samples.clone();
    let wav_handle = tauri::async_runtime::spawn_blocking(move || {
        crate::audio_toolkit::save_wav_file(&wav_path, &samples_for_wav)
    });

    let tm_for_transcribe = Arc::clone(&tm);
    let transcription_result = tauri::async_runtime::spawn_blocking(move || {
        tm_for_transcribe.complete_partial(samples, live_rx)
    })
    .await;

    let wav_saved = match wav_handle.await {
        Ok(Ok(())) => match crate::audio_toolkit::verify_wav_file(&wav_path_for_verify, sample_count)
        {
            Ok(()) => true,
            Err(e) => {
                error!("Partial WAV verification failed: {e}");
                false
            }
        },
        Ok(Err(e)) => {
            error!("Failed to save partial WAV file: {e}");
            false
        }
        Err(e) => {
            error!("Partial WAV save task panicked: {e}");
            false
        }
    };

    if rm.was_cancelled_since(cancel_generation) {
        debug!("Partial send cancelled before output handling");
        return;
    }

    let transcription = match transcription_result {
        Ok(Ok(t)) => t,
        Ok(Err(err)) => {
            error!("Partial transcription failed: {err}");
            notices::raise_without_overlay(
                &app,
                Notice::new(NoticeCode::TranscriptionFailed, NoticeSource::Dictation)
                    .with_detail(err.to_string()),
            );
            if wav_saved {
                if let Err(save_err) =
                    hm.save_entry(file_name, String::new(), post_process, None, None, None)
                {
                    error!("Failed to save failed partial history entry: {save_err}");
                }
            }
            return;
        }
        Err(err) => {
            error!("Partial transcription task panicked: {err}");
            return;
        }
    };

    let Transcription {
        text: raw_text,
        language,
    } = transcription;

    let Some(processed) = complete_unless_cancelled(
        process_transcription_output(&app, &raw_text, post_process),
        || rm.was_cancelled_since(cancel_generation),
    )
    .await
    else {
        debug!("Partial send cancelled during post-processing");
        return;
    };

    if rm.was_cancelled_since(cancel_generation) {
        debug!("Partial send cancelled before history/paste");
        return;
    }

    if wav_saved {
        if let Err(err) = hm.save_entry(
            file_name,
            raw_text,
            post_process,
            processed.post_processed_text.clone(),
            processed.post_process_prompt.clone(),
            language,
        ) {
            error!("Failed to save partial history entry: {err}");
        }
    }

    let Some(final_text) = complete_unless_cancelled(
        crate::transcription_hook::apply(&app, processed.final_text),
        || rm.was_cancelled_since(cancel_generation),
    )
    .await
    else {
        debug!("Partial send cancelled during transcription hook");
        return;
    };

    if final_text.trim().is_empty() || rm.was_cancelled_since(cancel_generation) {
        return;
    }

    let app_for_paste = app.clone();
    let post_process_failed = processed.post_process_failed;
    let paste_result = tauri::async_runtime::spawn_blocking(move || {
        utils::paste_with_options(
            final_text,
            app_for_paste,
            PasteOptions {
                auto_submit_override: Some(false),
                append_trailing_space_override: Some(true),
            },
        )
    })
    .await;

    match paste_result {
        Ok(Ok(utils::PasteOutcome::Pasted)) => {
            if post_process_failed {
                notices::raise_without_overlay(
                    &app,
                    Notice::new(NoticeCode::PostProcessFailed, NoticeSource::Dictation),
                );
            }
        }
        Ok(Ok(utils::PasteOutcome::Blocked)) => {
            notices::raise_without_overlay(
                &app,
                Notice::new(NoticeCode::PasteBlockedElevated, NoticeSource::Dictation),
            );
        }
        Ok(Err(e)) => {
            error!("Failed to paste partial transcription: {e}");
            notices::raise_without_overlay(
                &app,
                Notice::new(NoticeCode::PasteFailed, NoticeSource::Dictation),
            );
        }
        Err(e) => {
            error!("Partial paste task panicked: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_wav_filenames_are_unique_within_same_second() {
        let a = partial_wav_filename(1_700_000_000);
        let b = partial_wav_filename(1_700_000_000);
        assert_ne!(a, b);
        assert!(a.starts_with("handy-partial-1700000000-"));
        assert!(a.ends_with(".wav"));
    }

    #[test]
    fn fifo_channel_preserves_order_before_barrier() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (tx, mut rx) = tokio_mpsc::unbounded_channel::<(u32, Option<oneshot::Sender<()>>)>();
            let log = Arc::new(std::sync::Mutex::new(Vec::new()));
            let log_worker = Arc::clone(&log);

            tokio::spawn(async move {
                while let Some((id, barrier)) = rx.recv().await {
                    if let Some(done) = barrier {
                        let _ = done.send(());
                    } else {
                        log_worker.lock().unwrap().push(id);
                    }
                }
            });

            tx.send((1, None)).unwrap();
            tx.send((2, None)).unwrap();
            tx.send((3, None)).unwrap();
            let (done_tx, done_rx) = oneshot::channel();
            tx.send((0, Some(done_tx))).unwrap();
            done_rx.await.unwrap();

            assert_eq!(*log.lock().unwrap(), vec![1, 2, 3]);
        });
    }

    #[test]
    fn has_pending_partials_tracks_counter() {
        PENDING_PARTIALS.store(0, Ordering::SeqCst);
        assert_eq!(has_pending_partials(), false);

        PENDING_PARTIALS.fetch_add(1, Ordering::SeqCst);
        assert_eq!(has_pending_partials(), true);

        PENDING_PARTIALS.store(0, Ordering::SeqCst);
        assert_eq!(has_pending_partials(), false);
    }
}
