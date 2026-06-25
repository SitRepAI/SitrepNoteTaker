//! Live transcription captions.
//!
//! While a dictation recording is active, this module periodically re-transcribes
//! the audio captured so far and emits the partial text to the recording overlay
//! so the user sees their words appear in near real-time. It is purely a preview:
//! the authoritative transcript still comes from the single full transcription
//! performed when recording stops (see [`crate::actions`]).
//!
//! It reuses the existing audio pipeline: resampled 16 kHz mono frames arrive via
//! the recorder's monitor callback (the same stream the wake-word listener uses)
//! and are buffered here while a session is active. A background worker snapshots
//! that buffer on an interval and runs it through the already-loaded model.

use crate::managers::transcription::TranscriptionManager;
use log::debug;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const SAMPLE_RATE: usize = 16_000;

/// Maximum audio retained for a live preview. Bounds per-tick transcription cost;
/// the caption shows the most recent ~20s of speech.
const LIVE_MAX_SAMPLES: usize = SAMPLE_RATE * 20;
/// Minimum audio before attempting a preview transcription (~0.25s).
const LIVE_MIN_SAMPLES: usize = SAMPLE_RATE / 4;
/// Spacing between preview transcription attempts.
const LIVE_INTERVAL: Duration = Duration::from_millis(500);

const OVERLAY_WINDOW: &str = "recording_overlay";

#[derive(Clone, Serialize)]
struct PartialTranscript {
    text: String,
}

pub struct LiveTranscriber {
    app: AppHandle,
    /// User setting: whether live captions are enabled at all.
    enabled: Arc<AtomicBool>,
    /// Whether a recording session is currently in progress.
    active: Arc<AtomicBool>,
    buffer: Arc<Mutex<VecDeque<f32>>>,
    worker_started: AtomicBool,
}

impl LiveTranscriber {
    pub fn new(app: &AppHandle) -> Arc<Self> {
        Arc::new(Self {
            app: app.clone(),
            enabled: Arc::new(AtomicBool::new(false)),
            active: Arc::new(AtomicBool::new(false)),
            buffer: Arc::new(Mutex::new(VecDeque::with_capacity(LIVE_MAX_SAMPLES))),
            worker_started: AtomicBool::new(false),
        })
    }

    /// Reflect the user's `live_transcription_enabled` setting.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    /// Feed a resampled 16 kHz mono frame from the audio monitor callback.
    /// Cheap and lock-light; ignored unless a session is active and enabled.
    pub fn feed(&self, frame: &[f32]) {
        if !self.enabled.load(Ordering::Relaxed) || !self.active.load(Ordering::Relaxed) {
            return;
        }
        let mut buf = self.buffer.lock().unwrap();
        buf.extend(frame.iter().copied());
        let len = buf.len();
        if len > LIVE_MAX_SAMPLES {
            buf.drain(0..len - LIVE_MAX_SAMPLES);
        }
    }

    /// Begin a live caption session for a new recording.
    pub fn start_session(self: &Arc<Self>) {
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        self.buffer.lock().unwrap().clear();
        self.active.store(true, Ordering::SeqCst);
        self.emit_caption(String::new());
        self.ensure_worker();
    }

    /// End the live caption session. Stops buffering and preview transcription
    /// but keeps the last caption visible until [`Self::clear_caption`] is called.
    pub fn stop_session(&self) {
        if !self.active.swap(false, Ordering::SeqCst) {
            return;
        }
        self.buffer.lock().unwrap().clear();
    }

    /// End the live caption session and clear the on-screen caption.
    pub fn stop_session_and_clear(&self) {
        self.stop_session();
        self.clear_caption();
    }

    /// Clear the on-screen caption (call when the overlay is hidden).
    pub fn clear_caption(&self) {
        self.emit_caption(String::new());
    }

    fn emit_caption(&self, text: String) {
        if let Some(overlay) = self.app.get_webview_window(OVERLAY_WINDOW) {
            let _ = overlay.emit("partial-transcript", PartialTranscript { text });
        }
    }

    fn snapshot(&self) -> Vec<f32> {
        let buf = self.buffer.lock().unwrap();
        buf.iter().copied().collect()
    }

    fn ensure_worker(self: &Arc<Self>) {
        if self.worker_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let this = Arc::clone(self);
        std::thread::Builder::new()
            .name("live-transcription".into())
            .spawn(move || this.run())
            .expect("failed to spawn live-transcription worker");
    }

    fn run(self: Arc<Self>) {
        let mut last_run = Instant::now() - LIVE_INTERVAL;
        // Length of the buffer at the last transcription, to skip redundant work.
        let mut last_len = 0usize;

        loop {
            if !self.active.load(Ordering::Relaxed) || !self.enabled.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
                last_len = 0;
                continue;
            }

            if last_run.elapsed() < LIVE_INTERVAL {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }

            let Some(tm) = self.app.try_state::<Arc<TranscriptionManager>>() else {
                std::thread::sleep(Duration::from_millis(150));
                continue;
            };
            if !tm.is_model_loaded() {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }

            let window = self.snapshot();
            // Skip when there's nothing new or too little to transcribe.
            if window.len() < LIVE_MIN_SAMPLES || window.len() == last_len {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }

            last_run = Instant::now();
            last_len = window.len();

            match tm.transcribe(window) {
                Ok(text) => {
                    // Emit whenever we have text — including if the session ended
                    // while this call was in flight so the last partial still lands.
                    if !text.trim().is_empty() {
                        self.emit_caption(text);
                    }
                }
                Err(e) => debug!("Live transcription skipped: {e}"),
            }
        }
    }
}
