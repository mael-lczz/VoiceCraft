//! Dictation service: shortcut actions → record → transcribe → clean up (numbers, optional AI
//! clean-up) → paste (optionally Enter) → history. The output volume can be lowered while
//! recording.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, select, unbounded};
use cv_audio::capture::{CaptureError, Recorder};
use cv_audio::level::{is_speech_with, threshold_for};
use cv_dictation::{
    Action, EngineOutput, HotkeyMachine, Outcome, PasteContext, PasteDecision, PostOptions, Reason,
    SessionMachine, Transition, postprocess, with_trailing_space,
};
use cv_domain::app::{CopyReason, DictationNotice, DictationPhase, FailureKind, ModelState};
use cv_domain::settings::AppCategory;
use cv_domain::{ActivityGuard, ActivityKind};
use cv_platform_macos::paste;
use cv_platform_macos::permissions::{self, PermissionState};
use cv_platform_macos::shell;
use cv_platform_macos::system_volume;
use cv_storage::NewHistoryEntry;
use cv_transcription::tokenizer::join_words;

use super::engine::Priority;
use super::{Services, lang, now_ms};

/// Inputs of the dictation thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Action(Action),
    /// Start or stop from a button or the menu.
    Toggle,
    SettingsChanged,
}

/// How long the previous clipboard waits before being restored.
const RESTORE_DELAY: Duration = Duration::from_millis(750);
const POLL: Duration = Duration::from_millis(30);
/// Live preview: how often the end of the recording is transcribed, and how much of it
/// (14 s, inside the model's 15 s window).
const PREVIEW_EVERY: Duration = Duration::from_millis(700);
const PREVIEW_SAMPLES: usize = 14 * 16_000;
/// Longest wait for the AI clean-up before pasting the text as transcribed.
const AI_CLEANUP_TIMEOUT: Duration = Duration::from_secs(8);
/// Pause between pasting and pressing Enter, so the app has received the text.
const ENTER_DELAY: Duration = Duration::from_millis(250);

/// Output volume lowered for a dictation; put back when dropped (unless the user changed it
/// meanwhile).
struct VolumeGuard {
    original: f32,
    lowered: f32,
}

impl VolumeGuard {
    fn lower() -> Option<Self> {
        let original = system_volume::volume()?;
        let lowered = system_volume::ducked(original);
        (lowered < original && system_volume::set_volume(lowered))
            .then_some(Self { original, lowered })
    }
}

impl Drop for VolumeGuard {
    fn drop(&mut self) {
        let untouched = system_volume::volume().is_some_and(|v| (v - self.lowered).abs() < 0.02);
        if untouched {
            system_volume::set_volume(self.original);
        }
    }
}

struct Active {
    recorder: Recorder,
    target_pid: Option<i32>,
    /// App the text will go to (for the writing style and Enter).
    target_category: AppCategory,
    pasteboard_count: isize,
    started_ms: u64,
    _guard: ActivityGuard,
    volume: Option<VolumeGuard>,
    /// Live preview: transcription of the last seconds in progress, and when it was asked.
    preview: Option<Receiver<super::engine::TranscribeResult>>,
    preview_at: std::time::Instant,
    live_preview: bool,
}

struct Worker {
    sv: Services,
    hotkey: Arc<Mutex<HotkeyMachine>>,
    session: SessionMachine,
    active: Option<Active>,
}

/// Starts the dictation thread.
pub fn spawn(sv: Services, hotkey: Arc<Mutex<HotkeyMachine>>) -> anyhow::Result<Sender<Input>> {
    let (tx, rx) = unbounded();
    let max = sv.settings().dictation.max_duration_secs;
    thread::Builder::new()
        .name("cv-dictation".into())
        .spawn(move || {
            let mut w = Worker {
                sv,
                hotkey,
                session: SessionMachine::new(max),
                active: None,
            };
            w.run(&rx);
        })?;
    Ok(tx)
}

fn sound(name: &'static str, sv: &Services) {
    let s = sv.settings().dictation;
    if s.sounds_enabled {
        shell::play_sound(name, s.sound_volume);
    }
}

impl Worker {
    fn run(&mut self, rx: &Receiver<Input>) {
        loop {
            let input = if self.active.is_some() {
                match rx.recv_timeout(POLL) {
                    Ok(i) => Some(i),
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => None,
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(i) => Some(i),
                    Err(_) => return,
                }
            };
            match input {
                Some(Input::Action(a)) => self.act(a, rx),
                Some(Input::Toggle) => {
                    let a = if self.active.is_some() {
                        Action::Stop
                    } else {
                        Action::Start
                    };
                    self.act(a, rx);
                }
                Some(Input::SettingsChanged) => {
                    self.session
                        .set_max_duration_secs(self.sv.settings().dictation.max_duration_secs);
                }
                None => {}
            }
            self.poll_recording(rx);
        }
    }

    fn notice(&self, n: DictationNotice) {
        if let DictationNotice::Failed(kind) = &n {
            cv_storage::diagnostic::log("dictation", &format!("failed: {kind:?}"));
        }
        self.sv.set_state(|s| {
            s.notice = Some((n, now_ms()));
            s.dictation = DictationPhase::Idle;
            s.input_level = 0.0;
            s.dictation_preview.clear();
        });
    }

    fn reset_hotkey(&self) {
        if let Ok(mut h) = self.hotkey.lock() {
            h.reset();
        }
    }

    fn poll_recording(&mut self, rx: &Receiver<Input>) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let level = match active.recorder.poll() {
            Ok(new) => cv_audio::level::rms(new),
            Err(_) => 0.0,
        };
        // Map RMS (speech ≈ 0.01–0.2) to a 0–1 meter.
        let meter = (level * 8.0).sqrt().min(1.0);
        self.sv.state.update(|s| s.input_level = meter);
        if active.live_preview {
            if let Some(rx) = &active.preview
                && let Ok(result) = rx.try_recv()
            {
                active.preview = None;
                if let Ok(words) = result {
                    let text = join_words(&words);
                    self.sv.state.update(|s| s.dictation_preview = text);
                }
            }
            if active.preview.is_none() && active.preview_at.elapsed() >= PREVIEW_EVERY {
                active.preview_at = std::time::Instant::now();
                let tail = active.recorder.tail(PREVIEW_SAMPLES);
                if tail.len() >= 8_000 {
                    active.preview = Some(self.sv.engine.transcribe(tail, Priority::Background));
                }
            }
        }
        if let Some(a) = self.session.tick(now_ms()) {
            self.act(a, rx);
        }
    }

    fn act(&mut self, action: Action, rx: &Receiver<Input>) {
        let now = now_ms();
        if action == Action::Start && self.sv.state.get().model != ModelState::Ready {
            self.reset_hotkey();
            self.notice(DictationNotice::Failed(FailureKind::ModelNotReady));
            return;
        }
        match self.session.apply(action, now) {
            Transition::StartRecording => self.start(now),
            Transition::Transcribe { ticket } => self.stop_and_transcribe(ticket, rx),
            Transition::TooShort => {
                self.active = None;
                self.sv.set_state(|s| s.dictation = DictationPhase::Idle);
            }
            Transition::RecordingCancelled | Transition::TranscriptionCancelled => {
                self.active = None;
                self.reset_hotkey();
                self.notice(DictationNotice::Cancelled);
            }
            Transition::Ignored => {}
        }
    }

    fn start(&mut self, now: u64) {
        let settings = self.sv.settings().dictation;
        match Recorder::start(settings.microphone_uid.as_deref()) {
            Ok(recorder) => {
                let target = paste::frontmost_app();
                self.active = Some(Active {
                    recorder,
                    target_pid: target.as_ref().map(|a| a.pid),
                    target_category: target
                        .and_then(|a| a.bundle_id)
                        .map_or(AppCategory::Other, |b| AppCategory::from_bundle_id(&b)),
                    pasteboard_count: paste::pasteboard_change_count(),
                    started_ms: now,
                    _guard: self.sv.activity.begin(ActivityKind::Dictating),
                    // Not during a meeting: the other participants must stay audible.
                    preview: None,
                    preview_at: std::time::Instant::now(),
                    live_preview: settings.live_preview,
                    volume: (settings.lower_volume && self.sv.state.get().meeting.is_none())
                        .then(VolumeGuard::lower)
                        .flatten(),
                });
                sound("Tink", &self.sv);
                self.sv
                    .set_state(|s| s.dictation = DictationPhase::Recording { since_ms: now });
            }
            Err(e) => {
                self.session.abort();
                self.reset_hotkey();
                let kind = match e {
                    CaptureError::PermissionDenied => FailureKind::MicrophonePermission,
                    _ if permissions::microphone() != PermissionState::Granted => {
                        FailureKind::MicrophonePermission
                    }
                    _ => FailureKind::Microphone,
                };
                self.notice(DictationNotice::Failed(kind));
            }
        }
    }

    fn stop_and_transcribe(&mut self, ticket: u64, rx: &Receiver<Input>) {
        let Some(active) = self.active.take() else {
            self.session.abort();
            return;
        };
        let Active {
            recorder,
            target_pid,
            target_category,
            pasteboard_count,
            started_ms,
            _guard,
            volume,
            ..
        } = active;
        self.sv.state.update(|s| s.dictation_preview.clear());
        sound("Pop", &self.sv);
        self.sv.set_state(|s| {
            s.dictation = DictationPhase::Transcribing;
            s.input_level = 0.0;
        });
        let finished = recorder.finish();
        // The sound comes back as soon as the user stopped speaking.
        drop(volume);
        let samples = match finished {
            Ok(s) => s,
            Err(_) => {
                self.session.fail_transcription(ticket);
                self.notice(DictationNotice::Failed(FailureKind::Microphone));
                return;
            }
        };
        let settings = self.sv.settings();
        let threshold = threshold_for(settings.dictation.sensitivity);
        if !is_speech_with(&samples, threshold) {
            let out = EngineOutput {
                text: String::new(),
                speech_detected: false,
            };
            let _ = self.session.finish_transcription(ticket, &out);
            self.session.finish_paste();
            self.notice(DictationNotice::NothingHeard);
            return;
        }
        let duration_ms = samples.len() as u64 / 16;
        // Kept until the transcription succeeded, so a failure can be retried later.
        let backup = settings.history.enabled.then(|| samples.clone());
        let voice_sample = settings.meetings.learn_my_voice.then(|| samples.clone());
        let result = self.sv.engine.transcribe(samples, Priority::Dictation);
        // Wait for the result while still honouring Esc / cancel.
        let words = loop {
            select! {
                recv(result) -> r => break r.unwrap_or_else(|e| Err(e.to_string())),
                recv(rx) -> input => {
                    if let Ok(Input::Action(Action::Cancel)) = input {
                        let _ = self.session.apply(Action::Cancel, now_ms());
                        self.reset_hotkey();
                        self.notice(DictationNotice::Cancelled);
                        return;
                    }
                }
            }
        };
        let raw = match words {
            Ok(w) => join_words(&w),
            Err(_) => {
                self.session.fail_transcription(ticket);
                if let Some(samples) = backup {
                    self.keep_failed(&samples, started_ms, duration_ms);
                }
                self.notice(DictationNotice::Failed(FailureKind::Transcription));
                return;
            }
        };
        let out = EngineOutput {
            text: raw.clone(),
            speech_detected: true,
        };
        match self.session.finish_transcription(ticket, &out) {
            Outcome::Text(text) => {
                if let Some(samples) = voice_sample {
                    super::voice::learn(&self.sv, samples);
                }
                self.deliver(
                    &text,
                    &raw,
                    Target {
                        pid: target_pid,
                        category: target_category,
                        pasteboard_count,
                    },
                    started_ms,
                    duration_ms,
                );
                self.session.finish_paste();
            }
            Outcome::Empty => {
                self.session.finish_paste();
                self.notice(DictationNotice::NothingHeard);
            }
            Outcome::Discarded => {}
        }
    }

    fn deliver(&self, text: &str, raw: &str, target: Target, started_ms: u64, duration_ms: u64) {
        let Target {
            pid: target_pid,
            category,
            pasteboard_count,
        } = target;
        let settings = self.sv.settings();
        let d = &settings.dictation;
        let vocabulary: Vec<(String, String)> = self
            .sv
            .storage
            .list_vocab()
            .map(|v| v.into_iter().map(|e| (e.phrase, e.replacement)).collect())
            .unwrap_or_default();
        let language = lang::guess(text, &d.dictation_languages);
        let opts = PostOptions {
            language: language.clone(),
            light_cleanup: d.light_cleanup,
            voice_commands: d.voice_commands,
            vocabulary: &vocabulary,
            french_typography: true,
        };
        let text = match language.as_deref() {
            Some(lang) if d.numbers_to_digits => {
                cv_dictation::numbers::numbers_to_digits(text, lang)
            }
            _ => text.to_owned(),
        };
        let mut cleaned = postprocess(&text, &opts);
        if d.ai_cleanup
            && let Some(better) = self.ai_cleanup(&cleaned, d.app_styles.get(category), category)
        {
            cleaned = better;
        }
        let final_text = with_trailing_space(&cleaned, d.add_space_after_paste);
        if final_text.trim().is_empty() {
            self.notice(DictationNotice::NothingHeard);
            return;
        }
        let ctx = PasteContext {
            target_pid_at_start: target_pid,
            frontmost_pid_now: paste::frontmost_app().map(|a| a.pid),
            accessibility_granted: permissions::accessibility() == PermissionState::Granted,
            copy_only_setting: d.copy_only,
            pasteboard_changed_since_start: paste::pasteboard_change_count() != pasteboard_count,
        };
        let (notice, pasted) = match cv_dictation::paste::decide(&ctx) {
            PasteDecision::Paste => {
                let snapshot = paste::snapshot_pasteboard();
                let ours = paste::set_pasteboard_text(&final_text);
                paste::send_paste_shortcut();
                if d.press_enter.applies_to(category) {
                    let _ = thread::Builder::new().name("cv-enter".into()).spawn(|| {
                        thread::sleep(ENTER_DELAY);
                        paste::send_return_key();
                    });
                }
                let _ = thread::Builder::new()
                    .name("cv-restore".into())
                    .spawn(move || {
                        thread::sleep(RESTORE_DELAY);
                        if paste::pasteboard_change_count() == ours {
                            paste::restore_pasteboard(&snapshot);
                        }
                    });
                (DictationNotice::Pasted, true)
            }
            PasteDecision::CopyOnly(reason) => {
                paste::set_pasteboard_text(&final_text);
                (DictationNotice::CopiedOnly(copy_reason(reason)), false)
            }
        };
        if settings.history.enabled {
            let entry = NewHistoryEntry {
                created_at_ms: i64::try_from(started_ms).unwrap_or(i64::MAX),
                text: final_text.trim_end().to_owned(),
                raw_text: raw.to_owned(),
                engine: settings.transcription_model.id().to_owned(),
                language,
                duration_ms: i64::try_from(duration_ms).unwrap_or(i64::MAX),
                target_app: paste::frontmost_app().and_then(|a| a.bundle_id),
                pasted,
                audio_path: None,
            };
            if self.sv.storage.add_history(entry).is_ok() {
                let _ = self.sv.storage.prune_history(
                    settings.history.retention,
                    now_ms() as i64,
                    settings.history.deleted_stats.keep_when_automatic(),
                );
                super::menu::refresh(&self.sv);
                self.sv.state.update(|s| s.data_version += 1);
            }
        }
        self.notice(notice);
    }
}

/// Where the dictation goes.
struct Target {
    pid: Option<i32>,
    category: AppCategory,
    pasteboard_count: isize,
}

impl Worker {
    /// Saves the audio of a dictation that could not be transcribed and lists it in the
    /// History as "not transcribed", with a Retry button.
    fn keep_failed(&self, samples: &[f32], started_ms: u64, duration_ms: u64) {
        let dir = self.sv.paths.failed_dictations();
        let Ok(path) = super::failed::save(&dir, started_ms, samples) else {
            return;
        };
        let entry = NewHistoryEntry {
            created_at_ms: i64::try_from(started_ms).unwrap_or(i64::MAX),
            text: String::new(),
            raw_text: String::new(),
            engine: self.sv.settings().transcription_model.id().to_owned(),
            language: None,
            duration_ms: i64::try_from(duration_ms).unwrap_or(i64::MAX),
            target_app: None,
            pasted: false,
            audio_path: Some(path.to_string_lossy().into_owned()),
        };
        if self.sv.storage.add_history(entry).is_ok() {
            for gone in super::failed::prune(&dir) {
                let _ = self
                    .sv
                    .storage
                    .forget_history_audio(&gone.to_string_lossy());
            }
            self.sv.data_changed();
        }
    }

    /// Asks the AI provider to tidy the text; `None` keeps the text as transcribed (no answer
    /// in time, error, or an answer that fails the guard-rails).
    fn ai_cleanup(
        &self,
        text: &str,
        style: cv_domain::settings::WritingStyle,
        category: AppCategory,
    ) -> Option<String> {
        if text.split_whitespace().count() < 3 {
            return None;
        }
        let req = cv_llm::dictation_cleanup_request(text, style, category);
        let provider = super::ai::provider(&self.sv, cv_domain::AiJob::Dictation);
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = crossbeam_channel::bounded(1);
        let worker_cancel = cancel.clone();
        thread::Builder::new()
            .name("cv-cleanup".into())
            .spawn(move || {
                let result = provider.complete(&req, &mut |_| {}, &worker_cancel);
                let _ = tx.send(result);
            })
            .ok()?;
        match rx.recv_timeout(AI_CLEANUP_TIMEOUT) {
            Ok(Ok(answer)) => cv_llm::accept_cleanup(text, &answer),
            _ => {
                cancel.store(true, Ordering::SeqCst);
                None
            }
        }
    }
}

fn copy_reason(r: Reason) -> CopyReason {
    match r {
        Reason::Setting => CopyReason::Setting,
        Reason::NoAccessibility => CopyReason::NoAccessibility,
        Reason::AppChanged => CopyReason::AppChanged,
        Reason::NoTarget => CopyReason::NoTarget,
        Reason::PasteboardBusy => CopyReason::PasteboardBusy,
    }
}
