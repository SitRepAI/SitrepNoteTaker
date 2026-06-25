//! Voice wake-word activation.
//!
//! An always-on background listener that reuses the existing audio pipeline:
//!
//! 1. When enabled, the microphone is forced open (always-on mode) and the
//!    [`crate::audio_toolkit::AudioRecorder`] continuously forwards resampled
//!    16 kHz mono frames to [`WakeWordListener::feed`] via a monitor callback —
//!    independent of any active recording.
//! 2. A background worker streams those frames through Silero VAD to isolate a
//!    *complete* spoken utterance (speech onset → trailing silence). Only a
//!    short, wake-phrase-sized utterance is transcribed with the loaded model
//!    and matched **strictly** against the configured phrase. Matching a whole
//!    bounded utterance (instead of fuzzy-matching a fragment of a rolling
//!    window) is what keeps random speech from triggering it.
//! 3. On a match it plays a chime and drives the normal transcribe pipeline
//!    (via [`crate::TranscriptionCoordinator`]). The same VAD detects when the
//!    user stops speaking, so the command is endpointed promptly (no fixed
//!    multi-second wait) and the recording halo closes right away.
//!
//! UX note: the wake word is detected as a *standalone* utterance. Say the
//! phrase, pause briefly, then speak the command (the "Hey Siri" model). This
//! is deliberate — accepting "<phrase> <long command>" as one utterance is what
//! made the old matcher trigger-happy.

use crate::audio_feedback::play_wake_chime;
use crate::audio_toolkit::vad::{SileroVad, VoiceActivityDetector};
use crate::managers::audio::{AudioRecordingManager, MicrophoneMode};
use crate::managers::transcription::TranscriptionManager;
use crate::settings::get_settings;
use crate::TranscriptionCoordinator;
use log::{debug, error, info};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const SAMPLE_RATE: usize = 16_000;
/// Silero processes fixed 30 ms frames at 16 kHz.
const FRAME_SAMPLES: usize = SAMPLE_RATE * 30 / 1000; // 480
/// Speech probability threshold for the wake-word VAD. Slightly strict so faint
/// room noise is not treated as the start of an utterance.
const VAD_THRESHOLD: f32 = 0.5;
/// Maximum amount of audio retained in the feed buffer (worker backstop).
const BUFFER_CAP_SAMPLES: usize = SAMPLE_RATE * 5;
/// Context kept before speech onset so the transcriber sees the leading sound.
const PREROLL_FRAMES: usize = 6; // ~180 ms
/// Silence after speech that ends a *scanning* utterance (snappy segmentation).
const UTTERANCE_END_SILENCE: Duration = Duration::from_millis(350);
/// Ignore utterances shorter than this (clicks, lip noise).
const MIN_UTTERANCE: Duration = Duration::from_millis(180);
/// An utterance longer than this is clearly not a short wake phrase — discard
/// it without transcribing (saves CPU, avoids matching sentence fragments).
const MAX_WAKE_UTTERANCE: Duration = Duration::from_millis(1800);
/// Trailing silence that ends the note dictation after a trigger. A note is
/// longer-form than a quick command and has natural mid-thought pauses, so this
/// is generous (the note isn't pasted into a live app, so finalizing ~2s after
/// the user stops is fine).
const DICTATION_END_SILENCE: Duration = Duration::from_millis(2000);
/// Hard cap on a single wake-word dictation.
const DICTATION_MAX: Duration = Duration::from_secs(60);
/// If no command speech follows the wake word within this window, stop early.
const NO_SPEECH_TIMEOUT: Duration = Duration::from_secs(5);
/// Ignore audio for this long right after a trigger so the wake chime / mic-open
/// transient is not mistaken for the start of the command.
const CHIME_GUARD: Duration = Duration::from_millis(500);
/// Grace period while waiting for the recording pipeline to actually start.
const RECORDING_START_GRACE: Duration = Duration::from_millis(2000);
/// Minimum recording time before silence may end the session.
const MIN_RECORDING_BEFORE_SILENCE: Duration = Duration::from_millis(400);
/// Idle period after a trigger before scanning resumes.
const TRIGGER_COOLDOWN: Duration = Duration::from_millis(1200);

/// Wake word drives the "note" recording action: record → summarize → show in
/// the app, WITHOUT pasting into the active app (unlike the dictation shortcut).
const NOTE_BINDING: &str = "transcribe_note";

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Scanning,
    Dictating,
    Cooldown,
}

pub struct WakeWordListener {
    app: AppHandle,
    enabled: Arc<AtomicBool>,
    buffer: Arc<Mutex<VecDeque<f32>>>,
    worker_started: AtomicBool,
}

impl WakeWordListener {
    pub fn new(app: &AppHandle) -> Arc<Self> {
        Arc::new(Self {
            app: app.clone(),
            enabled: Arc::new(AtomicBool::new(false)),
            buffer: Arc::new(Mutex::new(VecDeque::with_capacity(BUFFER_CAP_SAMPLES))),
            worker_started: AtomicBool::new(false),
        })
    }

    /// Feed a resampled 16 kHz mono frame from the audio monitor callback.
    /// Cheap and lock-light so it is safe to call from the audio worker thread.
    pub fn feed(&self, frame: &[f32]) {
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        let mut buf = self.buffer.lock().unwrap();
        buf.extend(frame.iter().copied());
        let len = buf.len();
        if len > BUFFER_CAP_SAMPLES {
            buf.drain(0..len - BUFFER_CAP_SAMPLES);
        }
    }

    /// Enable or disable wake-word listening. Forces the microphone open while
    /// enabled and restores the user's microphone mode when disabled.
    pub fn set_enabled(self: &Arc<Self>, enabled: bool) {
        let was = self.enabled.swap(enabled, Ordering::SeqCst);
        if was == enabled {
            return;
        }

        if enabled {
            info!("Wake word listening enabled");
            if let Some(rm) = self.app.try_state::<Arc<AudioRecordingManager>>() {
                if let Err(e) = rm.update_mode(MicrophoneMode::AlwaysOn) {
                    debug!("Wake word: failed to force microphone always-on: {e}");
                }
            }
            // Warm the transcription model so the first detection is fast.
            if let Some(tm) = self.app.try_state::<Arc<TranscriptionManager>>() {
                tm.initiate_model_load();
            }
            self.ensure_worker();
        } else {
            info!("Wake word listening disabled");
            self.buffer.lock().unwrap().clear();
            // Restore on-demand mode unless the user explicitly keeps the mic on.
            if let Some(rm) = self.app.try_state::<Arc<AudioRecordingManager>>() {
                if !get_settings(&self.app).always_on_microphone {
                    let _ = rm.update_mode(MicrophoneMode::OnDemand);
                }
            }
        }
    }

    fn ensure_worker(self: &Arc<Self>) {
        if self.worker_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let this = Arc::clone(self);
        std::thread::Builder::new()
            .name("wake-word".into())
            .spawn(move || this.run())
            .expect("failed to spawn wake-word worker");
    }

    /// Pop exactly `n` samples from the front of the feed buffer (FIFO), or
    /// `None` if fewer than `n` are buffered yet.
    fn take_frame(&self, n: usize) -> Option<Vec<f32>> {
        let mut buf = self.buffer.lock().unwrap();
        if buf.len() < n {
            return None;
        }
        Some(buf.drain(0..n).collect())
    }

    fn clear_buffer(&self) {
        self.buffer.lock().unwrap().clear();
    }

    fn is_recording(&self) -> bool {
        self.app
            .try_state::<Arc<AudioRecordingManager>>()
            .map_or(false, |rm| rm.is_recording())
    }

    fn is_pipeline_idle(&self) -> bool {
        self.app
            .try_state::<TranscriptionCoordinator>()
            .map_or(true, |c| c.is_pipeline_idle())
    }

    fn is_pipeline_busy(&self) -> bool {
        self.is_recording() || !self.is_pipeline_idle()
    }

    fn send_toggle(&self) {
        if let Some(c) = self.app.try_state::<TranscriptionCoordinator>() {
            c.send_input(NOTE_BINDING, "wake_word", true, false);
        }
    }

    /// Resolve the bundled Silero VAD model and build a detector for the worker.
    fn build_vad(&self) -> Option<SileroVad> {
        let path = self
            .app
            .path()
            .resolve(
                "resources/models/silero_vad_v4.onnx",
                tauri::path::BaseDirectory::Resource,
            )
            .ok()?;
        match SileroVad::new(path.to_str()?, VAD_THRESHOLD) {
            Ok(v) => Some(v),
            Err(e) => {
                error!("Wake word: failed to load VAD model, detection disabled: {e}");
                None
            }
        }
    }

    fn run(self: Arc<Self>) {
        let Some(mut vad) = self.build_vad() else {
            return;
        };

        let mut state = State::Scanning;
        let mut preroll: VecDeque<f32> = VecDeque::with_capacity(PREROLL_FRAMES * FRAME_SAMPLES);
        let mut utterance: Vec<f32> = Vec::new();
        let mut in_utterance = false;
        let mut utterance_start = Instant::now();
        let mut last_speech = Instant::now();

        // Dictation bookkeeping.
        let mut dictation_start = Instant::now();
        let mut recording_since: Option<Instant> = None;
        let mut heard_command = false;
        let mut cooldown_until = Instant::now();

        let reset_scan = |vad: &mut SileroVad,
                          preroll: &mut VecDeque<f32>,
                          utterance: &mut Vec<f32>,
                          in_utterance: &mut bool| {
            vad.reset();
            preroll.clear();
            utterance.clear();
            *in_utterance = false;
        };

        loop {
            if !self.enabled.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
                state = State::Scanning;
                reset_scan(&mut vad, &mut preroll, &mut utterance, &mut in_utterance);
                continue;
            }

            let Some(frame) = self.take_frame(FRAME_SAMPLES) else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };

            let is_speech = vad
                .push_frame(&frame)
                .map(|f| f.is_speech())
                .unwrap_or(false);
            if is_speech {
                last_speech = Instant::now();
            }

            match state {
                State::Scanning => {
                    if !in_utterance {
                        if is_speech {
                            in_utterance = true;
                            utterance_start = Instant::now();
                            utterance.clear();
                            utterance.extend(preroll.iter().copied());
                            utterance.extend_from_slice(&frame);
                        } else {
                            preroll.extend(frame.iter().copied());
                            let cap = PREROLL_FRAMES * FRAME_SAMPLES;
                            let len = preroll.len();
                            if len > cap {
                                preroll.drain(0..len - cap);
                            }
                        }
                        continue;
                    }

                    // Inside an utterance: keep collecting audio.
                    utterance.extend_from_slice(&frame);
                    let dur = utterance_start.elapsed();

                    if dur >= MAX_WAKE_UTTERANCE {
                        // Too long to be a short wake phrase — discard.
                        reset_scan(&mut vad, &mut preroll, &mut utterance, &mut in_utterance);
                        continue;
                    }

                    if last_speech.elapsed() < UTTERANCE_END_SILENCE {
                        continue; // still speaking
                    }

                    // Utterance complete.
                    in_utterance = false;
                    preroll.clear();
                    let captured = std::mem::take(&mut utterance);

                    if dur < MIN_UTTERANCE || self.is_pipeline_busy() {
                        continue;
                    }
                    let Some(tm) = self.app.try_state::<Arc<TranscriptionManager>>() else {
                        continue;
                    };
                    if !tm.is_model_loaded() {
                        tm.initiate_model_load();
                        continue;
                    }

                    let phrase = get_settings(&self.app).wake_word_phrase;
                    match tm.transcribe(captured) {
                        Ok(text) => {
                            if !text.trim().is_empty() {
                                debug!("Wake scan heard: '{}'", text.trim());
                            }
                            if phrase_matches(&text, &phrase) {
                                info!("Wake word '{}' detected", phrase.trim());
                                self.clear_buffer();
                                play_wake_chime(&self.app);
                                self.send_toggle();

                                // Wait for the pipeline to actually start recording.
                                let mut started = false;
                                for _ in 0..40 {
                                    if self.is_recording() || !self.is_pipeline_idle() {
                                        started = true;
                                        break;
                                    }
                                    std::thread::sleep(Duration::from_millis(100));
                                }
                                if !started {
                                    debug!("Wake word: recording did not start, resuming scan");
                                    self.clear_buffer();
                                    reset_scan(
                                        &mut vad,
                                        &mut preroll,
                                        &mut utterance,
                                        &mut in_utterance,
                                    );
                                    continue;
                                }

                                dictation_start = Instant::now();
                                last_speech = Instant::now();
                                recording_since = None;
                                heard_command = false;
                                reset_scan(
                                    &mut vad,
                                    &mut preroll,
                                    &mut utterance,
                                    &mut in_utterance,
                                );
                                // Discard the buffered wake word + chime + the
                                // wait-for-recording gap so endpointing tracks
                                // only fresh command audio (no early cut-off).
                                self.clear_buffer();
                                state = State::Dictating;
                            }
                        }
                        Err(e) => debug!("Wake scan transcription skipped: {e}"),
                    }
                }

                State::Dictating => {
                    let recording = self.is_recording();
                    if recording {
                        if recording_since.is_none() {
                            recording_since = Some(Instant::now());
                        }
                    } else {
                        recording_since = None;
                    }
                    // Skip the wake-chime / mic-open transient before counting
                    // command speech.
                    let past_chime = dictation_start.elapsed() >= CHIME_GUARD;
                    if is_speech && recording && past_chime {
                        heard_command = true;
                    }

                    let past_min_record = recording_since
                        .map_or(false, |t| t.elapsed() >= MIN_RECORDING_BEFORE_SILENCE);

                    // Only endpoint on trailing silence once the user has actually
                    // begun the command — otherwise the natural pause right after
                    // the wake word would close the halo instantly. Until then we
                    // wait (up to NO_SPEECH_TIMEOUT) for the command to start.
                    let ended = recording
                        && heard_command
                        && past_min_record
                        && last_speech.elapsed() >= DICTATION_END_SILENCE;

                    let timed_out = dictation_start.elapsed() >= DICTATION_MAX;

                    // No command spoken shortly after the wake word.
                    let waiting = !recording && dictation_start.elapsed() < RECORDING_START_GRACE;
                    let no_speech = !heard_command
                        && !waiting
                        && dictation_start.elapsed() >= NO_SPEECH_TIMEOUT;

                    if ended || timed_out || no_speech {
                        if recording {
                            info!(
                                "Wake dictation ending after {:.1}s silence",
                                last_speech.elapsed().as_secs_f32()
                            );
                            self.send_toggle();
                        }
                        cooldown_until = Instant::now() + TRIGGER_COOLDOWN;
                        recording_since = None;
                        state = State::Cooldown;
                    }
                }

                State::Cooldown => {
                    if Instant::now() >= cooldown_until && self.is_pipeline_idle() {
                        self.clear_buffer();
                        reset_scan(&mut vad, &mut preroll, &mut utterance, &mut in_utterance);
                        last_speech = Instant::now();
                        state = State::Scanning;
                    }
                    // Otherwise we simply keep draining frames (discarding them)
                    // until the pipeline is idle and the cooldown elapses.
                }
            }
        }
    }
}

/// Reduce text to lowercase alphanumerics + single spaces for tolerant matching.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

/// Levenshtein edit distance between two char slices.
fn edit_distance(a: &[char], b: &[char]) -> usize {
    let n = a.len();
    let m = b.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];
    for i in 1..=n {
        curr[0] = i;
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[m]
}

/// Whether a **bounded, wake-phrase-sized utterance** is the wake phrase.
///
/// Tolerant to spacing ("sit rep" vs "sitrep"), surrounding punctuation, and a
/// small number of phonetic mis-transcriptions — but strict about length: the
/// utterance must be roughly the size of the phrase. A whole sentence that
/// merely *contains* something phrase-like is rejected, which is what stops
/// random speech (e.g. "serious", "curious", "discuss") from matching "citrus".
fn phrase_matches(transcript: &str, phrase: &str) -> bool {
    let norm_phrase = normalize(phrase);
    if norm_phrase.is_empty() {
        return false;
    }
    let norm_text = normalize(transcript);
    if norm_text.is_empty() {
        return false;
    }

    // Exact (spaced or despaced) match — the common, clean case.
    if norm_text == norm_phrase {
        return true;
    }
    let dp: Vec<char> = norm_phrase.chars().filter(|c| !c.is_whitespace()).collect();
    let dt: Vec<char> = norm_text.chars().filter(|c| !c.is_whitespace()).collect();
    if dt == dp {
        return true;
    }

    let p = dp.len();
    if p < 3 || dt.len() < 3 {
        return false;
    }
    // The utterance must be about phrase-sized. This is the key guard against
    // matching a fragment of a longer sentence.
    if dt.len() > p + 4 {
        return false;
    }

    // Tight tolerance: 1 edit for short phrases, at most 2 for long ones.
    let tolerance = (p / 6).clamp(1, 2);

    // Compare the whole utterance, then a few prefix lengths near the phrase
    // size (covers a trailing mis-heard sound or dropped final letter).
    if edit_distance(&dt, &dp) <= tolerance {
        return true;
    }
    let lo = p.saturating_sub(1).max(3);
    let hi = (p + 2).min(dt.len());
    for w in lo..=hi {
        if edit_distance(&dt[..w], &dp) <= tolerance {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_clean_phrase_and_spacing_variants() {
        assert!(phrase_matches("citrus", "citrus"));
        assert!(phrase_matches("Citrus.", "citrus"));
        assert!(phrase_matches("hey sitrep", "hey sitrep"));
        assert!(phrase_matches("hey sit rep", "hey sitrep"));
    }

    #[test]
    fn tolerates_small_mistranscriptions() {
        // One-edit phonetic slips of a cleanly-spoken short phrase.
        assert!(phrase_matches("sitrus", "citrus"));
        assert!(phrase_matches("citros", "citrus"));
    }

    #[test]
    fn rejects_similar_but_different_words() {
        assert!(!phrase_matches("serious", "citrus"));
        assert!(!phrase_matches("curious", "citrus"));
        assert!(!phrase_matches("discuss", "citrus"));
        assert!(!phrase_matches("send us", "citrus"));
    }

    #[test]
    fn rejects_sentences_containing_the_phrase() {
        // Standalone-utterance design: a long utterance is never the wake word.
        assert!(!phrase_matches("citrus open the door right now", "citrus"));
        assert!(!phrase_matches("hey sitrep open the door", "hey sitrep"));
        assert!(!phrase_matches(
            "i work remotely for a company",
            "hey sitrep"
        ));
    }

    #[test]
    fn rejects_empty() {
        assert!(!phrase_matches("anything", ""));
        assert!(!phrase_matches("", "citrus"));
    }
}
