//! Background services and their wiring. See ARCHITECTURE.md section 2.

pub mod ai;
pub mod calls;
pub mod dictation;
pub mod echo;
pub mod engine;
pub mod failed;
pub mod file_job;
pub mod lang;
pub mod meeting;
pub mod menu;
pub mod model;
pub mod pill;
pub mod recording;
pub mod retranscribe;
pub mod speakers;
pub mod tidy;
pub mod voice;

use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender, unbounded};
use cv_dictation::HotkeyMachine;
use cv_domain::app::{Command, LiveState, Permission, PrivacyPaneId, SharedState};
use cv_domain::{Activity, Settings};
use cv_i18n::{I18n, Lang};
use cv_platform_macos::hotkey::HotkeyTap;
use cv_platform_macos::permissions::{self, PermissionState, PrivacyPane};
use cv_storage::{AppPaths, Storage};

use engine::Engine;
use model::ModelController;

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Repaint hook set by the UI once it exists.
pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// Everything the services share. Cheap to clone.
#[derive(Clone)]
pub struct Services {
    pub storage: Arc<Storage>,
    pub paths: AppPaths,
    pub state: SharedState,
    pub settings: Arc<RwLock<Settings>>,
    pub activity: Activity,
    pub engine: Engine,
    pub i18n: Arc<RwLock<I18n>>,
    pub system_lang: Lang,
    pub repaint: Repaint,
    pub commands: Sender<Command>,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Services")
    }
}

impl Services {
    /// Updates the live state and asks the UI to redraw.
    pub fn set_state(&self, f: impl FnOnce(&mut LiveState)) {
        self.state.update(f);
        pill::wake();
        (self.repaint)();
    }

    /// Current settings (copy).
    pub fn settings(&self) -> Settings {
        self.settings.read().map(|s| s.clone()).unwrap_or_default()
    }

    /// Translates a key with the current UI language.
    pub fn t(&self, key: &str) -> String {
        self.i18n
            .read()
            .map(|i| i.t(key))
            .unwrap_or_else(|_| key.to_owned())
    }

    /// Translates a key with arguments.
    pub fn t_args(&self, key: &str, args: &[(&str, cv_i18n::Arg)]) -> String {
        self.i18n
            .read()
            .map(|i| i.t_args(key, args))
            .unwrap_or_else(|_| key.to_owned())
    }

    /// Signals that stored data changed (lists must reload).
    pub fn data_changed(&self) {
        self.set_state(|s| s.data_version += 1);
    }
}

/// Resolves the UI language from settings.
pub fn ui_lang(settings: &Settings, system: Lang) -> Lang {
    match settings.ui_language {
        cv_domain::UiLanguage::System => system,
        cv_domain::UiLanguage::En => Lang::En,
        cv_domain::UiLanguage::Fr => Lang::Fr,
    }
}

fn permission(p: PermissionState) -> Permission {
    match p {
        PermissionState::Granted => Permission::Granted,
        PermissionState::Denied => Permission::Denied,
        PermissionState::NotAsked => Permission::NotAsked,
    }
}

/// Handles to the running services.
pub struct Core {
    pub services: Services,
    model: ModelController,
    dictation: Sender<dictation::Input>,
    hotkey: Arc<Mutex<HotkeyMachine>>,
    /// Set while the user records a new shortcut (Settings › Dictation).
    capture: Capture,
    meeting: Mutex<Option<meeting::MeetingHandle>>,
    ai: ai::AiService,
    files: file_job::FileJobs,
    calls: calls::CallDetector,
}

impl Core {
    /// Starts every background service. Call after the AppKit app object exists.
    pub fn start(services: Services, commands: Receiver<Command>) -> anyhow::Result<()> {
        let settings = services.settings();
        let hotkey = Arc::new(Mutex::new(HotkeyMachine::new(
            settings.dictation.hotkey,
            settings.dictation.mode,
        )));
        let dictation = dictation::spawn(services.clone(), hotkey.clone())?;
        let model = ModelController::new(cv_models::ModelStore::new(services.paths.models()));
        model.startup(&services);
        // Which providers already have a key (read once, off the main thread).
        let keys_sv = services.clone();
        let _ = thread::Builder::new()
            .name("vc-keys".into())
            .spawn(move || {
                let mut keys = cv_domain::app::ApiKeysPresent::default();
                for kind in cv_domain::settings::ProviderKind::WITH_KEYS {
                    keys.set(kind, ai::api_key(kind).is_some());
                }
                keys_sv.set_state(|s| s.api_keys = keys);
            });
        let core = Core {
            services,
            model,
            dictation,
            hotkey,
            capture: Capture::default(),
            meeting: Mutex::new(None),
            ai: ai::AiService::default(),
            files: file_job::FileJobs::default(),
            calls: calls::CallDetector::default(),
        };
        core.start_permission_watch();
        core.calls.spawn(core.services.clone());
        // Meetings the last run could not finish. Listed now, before any command is read, so a
        // meeting started meanwhile is never taken for one of them.
        let unfinished: Vec<cv_domain::MeetingId> = core
            .services
            .storage
            .unfinished_meetings()
            .map(|m| m.into_iter().map(|m| m.id).collect())
            .unwrap_or_default();
        if !unfinished.is_empty() {
            let recover_sv = core.services.clone();
            let _ = thread::Builder::new()
                .name("cv-recover".into())
                .spawn(move || {
                    // The speech model is needed to finish them.
                    while recover_sv.state.get().model != cv_domain::app::ModelState::Ready {
                        thread::sleep(Duration::from_secs(1));
                    }
                    retranscribe::recover_unfinished(&recover_sv, &unfinished);
                });
        }
        // Old audio of failed dictations goes once it is past the limits.
        let paths = core.services.paths.clone();
        let prune_sv = core.services.clone();
        let _ = thread::Builder::new()
            .name("cv-prune".into())
            .spawn(move || {
                meeting::retitle_old_defaults(&prune_sv);
                cv_storage::prune_safety_copies(&prune_sv.paths);
                if recording::prune(&prune_sv) {
                    prune_sv.data_changed();
                }
                for gone in failed::prune(&paths.failed_dictations()) {
                    let _ = prune_sv
                        .storage
                        .forget_history_audio(&gone.to_string_lossy());
                }
            });
        apply_window_settings(&core.services);
        voice::publish(&core.services);
        pill::spawn(core.services.clone())?;
        menu::install(&core.services);
        pause_when_sleeping(&core.services);
        thread::Builder::new()
            .name("cv-commands".into())
            .spawn(move || core.run(&commands))?;
        Ok(())
    }

    /// Polls permissions; starts the keyboard listener once Accessibility is granted.
    fn start_permission_watch(&self) {
        let sv = self.services.clone();
        let hotkey = self.hotkey.clone();
        let dictation = self.dictation.clone();
        let capture = self.capture.clone();
        let _ = thread::Builder::new()
            .name("cv-permissions".into())
            .spawn(move || {
                let mut tap: Option<HotkeyTap> = None;
                loop {
                    let mic = permission(permissions::microphone());
                    let ax = permission(permissions::accessibility());
                    let system_audio = permission(permissions::system_audio());
                    if tap.is_none() && ax == Permission::Granted {
                        tap = start_hotkey(
                            hotkey.clone(),
                            dictation.clone(),
                            capture.clone(),
                            sv.clone(),
                        )
                        .ok();
                    }
                    let active = tap.is_some();
                    let s = sv.state.get();
                    if s.mic_permission != mic
                        || s.accessibility_permission != ax
                        || s.system_audio_permission != system_audio
                        || s.hotkey_active != active
                    {
                        sv.set_state(|s| {
                            s.mic_permission = mic;
                            s.accessibility_permission = ax;
                            s.system_audio_permission = system_audio;
                            s.hotkey_active = active;
                        });
                    }
                    thread::sleep(Duration::from_secs(2));
                }
            });
    }

    fn run(self, commands: &Receiver<Command>) {
        while let Ok(cmd) = commands.recv() {
            self.handle(cmd);
        }
    }

    fn handle(&self, cmd: Command) {
        let sv = &self.services;
        match cmd {
            Command::StartModelDownload => self.model.download(sv),
            Command::DownloadModel(model) => self.model.download_other(sv, model),
            Command::ReloadModel => self.model.startup(sv),
            Command::DeleteModel(model) => self.model.delete(sv, model),
            Command::CancelModelDownload => self.model.cancel(),
            Command::RequestMicrophone => {
                let sv2 = sv.clone();
                permissions::request_microphone(move |granted| {
                    let p = if granted {
                        Permission::Granted
                    } else {
                        Permission::Denied
                    };
                    sv2.set_state(|s| s.mic_permission = p);
                });
            }
            Command::RequestSystemAudio => request_system_audio(sv),
            Command::RequestAccessibility => {
                let p = permission(permissions::request_accessibility());
                sv.set_state(|s| s.accessibility_permission = p);
            }
            Command::OpenPrivacyPane(pane) => {
                let pane = match pane {
                    PrivacyPaneId::Microphone => PrivacyPane::Microphone,
                    PrivacyPaneId::Accessibility => PrivacyPane::Accessibility,
                    PrivacyPaneId::AudioCapture => PrivacyPane::AudioCapture,
                };
                permissions::open_privacy_pane(pane);
            }
            Command::StartShortcutCapture => {
                use cv_domain::app::{ShortcutCapture, ShortcutRejection};
                if !sv.state.get().hotkey_active {
                    sv.set_state(|s| {
                        s.shortcut_capture =
                            ShortcutCapture::Rejected(ShortcutRejection::NoAccessibility)
                    });
                } else if let Ok(mut slot) = self.capture.lock() {
                    if let Ok(mut h) = self.hotkey.lock() {
                        h.reset();
                    }
                    *slot = Some(cv_dictation::ShortcutRecorder::new());
                    sv.set_state(|s| s.shortcut_capture = ShortcutCapture::Listening);
                }
            }
            Command::CancelShortcutCapture => {
                if let Ok(mut slot) = self.capture.lock() {
                    *slot = None;
                }
                sv.set_state(|s| s.shortcut_capture = cv_domain::app::ShortcutCapture::Idle);
            }
            Command::ToggleDictation => {
                let _ = self.dictation.send(dictation::Input::Toggle);
            }
            Command::StopDictation | Command::CancelDictation => {
                // The shortcut may be latched (tap mode): clear it so the next press starts fresh.
                if let Ok(mut h) = self.hotkey.lock() {
                    h.reset();
                }
                let action = if cmd == Command::StopDictation {
                    cv_dictation::Action::Stop
                } else {
                    cv_dictation::Action::Cancel
                };
                let _ = self.dictation.send(dictation::Input::Action(action));
            }
            Command::SettingsChanged(new) => {
                if let Ok(mut h) = self.hotkey.lock() {
                    h.set_config(new.dictation.hotkey, new.dictation.mode);
                }
                let lang = ui_lang(&new, sv.system_lang);
                if let Ok(mut s) = sv.settings.write() {
                    *s = *new;
                }
                if let (Ok(i18n), Ok(mut slot)) = (I18n::new(lang), sv.i18n.write()) {
                    *slot = i18n;
                }
                let _ = self.dictation.send(dictation::Input::SettingsChanged);
                apply_window_settings(sv);
                crate::updates::apply_preferences(&sv.settings());
                menu::refresh(sv);
            }
            Command::SetApiKey { provider, key } => {
                let key = key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
                if let Some(account) = provider.keychain_account() {
                    let saved = cv_platform_macos::keychain::set(account, key.as_deref()).is_ok();
                    let present = saved && key.is_some();
                    sv.set_state(|s| s.api_keys.set(provider, present));
                    if present {
                        self.ai.list_models(sv, provider);
                    }
                }
            }
            Command::ListAiModels(provider) => self.ai.list_models(sv, provider),
            Command::Quit => {
                if sv.state.get().meeting.is_some() {
                    // A meeting records: the main window asks first.
                    sv.set_state(|s| {
                        s.quit_confirm = true;
                        s.focus_request = Some((cv_domain::app::FocusTarget::Main, now_ms()));
                    });
                    cv_platform_macos::shell::activate_app();
                } else {
                    std::process::exit(0);
                }
            }
            Command::ConfirmQuit(quit) => {
                sv.set_state(|s| s.quit_confirm = false);
                if quit {
                    self.stop_meeting_then_quit();
                }
            }
            Command::Relaunch => {
                // A tiny shell waits for this process to end, then reopens the bundle.
                let bundle = cv_platform_macos::shell::bundle_path();
                let pid = std::process::id().to_string();
                let script =
                    "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; /usr/bin/open \"$0\"";
                if std::process::Command::new("/bin/sh")
                    .args(["-c", script, &bundle, &pid])
                    .spawn()
                    .is_ok()
                {
                    std::process::exit(0);
                }
            }
            // Meetings, AI tasks and updates are wired in their own services.
            other => self.handle_more(other),
        }
    }

    fn handle_more(&self, cmd: Command) {
        let sv = &self.services;
        match cmd {
            Command::StartMeeting => {
                use cv_domain::app::ModelState;
                sv.set_state(|s| s.call_suggestion = None);
                // Without the speech model nothing could be transcribed: say so instead of
                // recording a meeting that stays empty. (While it loads, the parts wait for it.)
                let model = sv.state.get().model;
                if !matches!(
                    model,
                    ModelState::Ready | ModelState::Loading | ModelState::Unknown
                ) {
                    meeting::alert(sv, cv_domain::app::MeetingAlert::ModelNotReady);
                    return;
                }
                if let Ok(mut slot) = self.meeting.lock()
                    && sv.state.get().meeting.is_none()
                {
                    *slot = meeting::start(sv);
                }
            }
            Command::StopMeeting => {
                if let Ok(mut slot) = self.meeting.lock()
                    && let Some(handle) = slot.take()
                {
                    handle.stop();
                }
            }
            Command::MarkMoment => {
                if let Some(m) = sv.state.get().meeting.filter(|m| !m.is_paused()) {
                    let at = i64::try_from(m.elapsed_ms(now_ms())).unwrap_or(0);
                    if sv.storage.add_mark(m.id, at).is_ok() {
                        meeting::alert(sv, cv_domain::app::MeetingAlert::Marked);
                        sv.data_changed();
                    }
                }
            }
            Command::DeleteMark(id) => {
                if sv.storage.delete_mark(id).is_ok() {
                    sv.data_changed();
                }
            }
            Command::PauseMeetingForSleep => {
                if let Ok(slot) = self.meeting.lock()
                    && let Some(handle) = slot.as_ref()
                    && sv.state.get().meeting.is_some_and(|m| !m.is_paused())
                {
                    handle.set_paused(true);
                    sv.set_state(|s| {
                        if let Some(m) = s.meeting.as_mut() {
                            m.paused_by_sleep = true;
                        }
                    });
                    cv_storage::diagnostic::log("meeting", "the Mac goes to sleep: meeting paused");
                }
            }
            Command::SetMeetingPaused(paused) => {
                if let Ok(slot) = self.meeting.lock()
                    && let Some(handle) = slot.as_ref()
                {
                    handle.set_paused(paused);
                }
            }
            Command::SetMeetingMicMuted(muted) => {
                if let Ok(slot) = self.meeting.lock()
                    && let Some(handle) = slot.as_ref()
                {
                    handle.set_muted(muted);
                    sv.set_state(|s| {
                        if let Some(m) = s.meeting.as_mut() {
                            m.mic_muted = muted;
                        }
                    });
                }
            }
            Command::Summarize { meeting, prompt } => self.ai.summarize(sv, meeting, prompt),
            Command::Merge {
                meetings,
                prompt,
                title,
            } => self.ai.merge(sv, meetings, prompt, title),
            Command::AskMeeting { meeting, question } => self.ai.ask(sv, meeting, question),
            Command::AskAllMeetings(question) => self.ai.ask_all(sv, question),
            Command::ClearAllMeetingsChat => {
                if sv.storage.clear_global_chat().is_ok() {
                    sv.data_changed();
                }
            }
            Command::ClearMeetingChat(meeting) => {
                if sv.storage.clear_chat(meeting).is_ok() {
                    sv.data_changed();
                }
            }
            Command::TranscribeFile(path) => self.files.start(sv, path),
            Command::RetranscribeMeeting(id) => {
                let live = sv.state.get().meeting.is_some_and(|m| m.id == id);
                if !live {
                    retranscribe::start(sv, id);
                }
            }
            Command::DismissCallSuggestion => self.calls.dismiss(sv),
            Command::RetryDictation(id) => retry_dictation(sv, id),
            Command::ForgetMyVoice => voice::forget(sv),
            Command::CancelFileJob => self.files.cancel(sv),
            Command::CancelAi => self.ai.cancel(),
            Command::TestAiProvider => self.ai.test(sv),
            Command::CheckForUpdates => {
                sv.set_state(|s| s.update.checking = true);
                crate::updates::check_now();
            }
            _ => {}
        }
    }
}

impl Core {
    /// Stops the meeting, lets it save its recording and its last lines, then quits. Gives up
    /// waiting after a while: what is left is finished at the next launch.
    fn stop_meeting_then_quit(&self) {
        if let Ok(mut slot) = self.meeting.lock()
            && let Some(handle) = slot.take()
        {
            handle.stop();
        }
        let activity = self.services.activity.clone();
        let spawned = thread::Builder::new()
            .name("cv-quit".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                while activity.count(cv_domain::ActivityKind::Recording) > 0
                    && started.elapsed() < QUIT_WAIT
                {
                    thread::sleep(Duration::from_millis(100));
                }
                std::process::exit(0);
            });
        if spawned.is_err() {
            std::process::exit(0);
        }
    }
}

/// Longest wait for a meeting to finish when quitting.
const QUIT_WAIT: Duration = Duration::from_secs(120);

/// Applies the pill position and the Dock icon setting. A click on the Dock icon brings the
/// main window back.
fn apply_window_settings(sv: &Services) {
    use cv_domain::settings::PillPosition;
    use cv_platform_macos::pill::{PillAnchor, set_anchor};
    let settings = sv.settings();
    set_anchor(match settings.dictation.pill_position {
        PillPosition::Left => PillAnchor::Left,
        PillPosition::Center => PillAnchor::Center,
        PillPosition::Right => PillAnchor::Right,
    });
    let reopen_sv = sv.clone();
    cv_platform_macos::shell::set_dock_visible(settings.show_in_dock, move || {
        reopen_sv.set_state(|s| {
            s.focus_request = Some((cv_domain::app::FocusTarget::Main, now_ms()));
        });
    });
}

/// Most time the Mac's sleep waits for the meeting to let the microphone go.
const SLEEP_WAIT: Duration = Duration::from_secs(2);

/// A meeting that records is paused when the Mac goes to sleep (lid closed, Apple menu ›
/// Sleep); on waking, the pill offers to resume it.
fn pause_when_sleeping(sv: &Services) {
    let sv = sv.clone();
    cv_platform_macos::power::on_sleep_and_wake(move |event| {
        use cv_platform_macos::power::SleepEvent;
        match event {
            SleepEvent::WillSleep => {
                if !sv.state.get().meeting.is_some_and(|m| !m.is_paused()) {
                    return;
                }
                let _ = sv.commands.send(Command::PauseMeetingForSleep);
                let started = std::time::Instant::now();
                while started.elapsed() < SLEEP_WAIT
                    && sv.state.get().meeting.is_some_and(|m| !m.is_paused())
                {
                    thread::sleep(Duration::from_millis(50));
                }
            }
            SleepEvent::DidWake => menu::refresh(&sv),
        }
    });
}

/// Shared slot for the shortcut recorder (`Some` while recording a new shortcut).
pub type Capture = Arc<Mutex<Option<cv_dictation::ShortcutRecorder>>>;

/// While a shortcut is being recorded, key events go to the recorder (and are swallowed so
/// they do not type anything); otherwise they drive the dictation shortcut.
fn start_hotkey(
    machine: Arc<Mutex<HotkeyMachine>>,
    dictation: Sender<dictation::Input>,
    capture: Capture,
    sv: Services,
) -> Result<HotkeyTap, cv_platform_macos::hotkey::HotkeyError> {
    use cv_dictation::RecorderOutcome;
    use cv_domain::app::ShortcutCapture;
    HotkeyTap::start(Box::new(move |ev| {
        if let Ok(mut slot) = capture.lock()
            && let Some(recorder) = slot.as_mut()
        {
            if let Some(outcome) = recorder.on_event(ev) {
                *slot = None;
                let state = match outcome {
                    RecorderOutcome::Captured(h) => ShortcutCapture::Captured(h),
                    RecorderOutcome::Rejected(r) => ShortcutCapture::Rejected(r),
                    RecorderOutcome::Cancelled => ShortcutCapture::Idle,
                };
                sv.set_state(|s| s.shortcut_capture = state);
            }
            return ev.kind != cv_platform_macos::hotkey::KeyKind::FlagsChanged;
        }
        // ⌃⌥M marks the moment while a meeting records (other apps never see it then).
        if is_mark_shortcut(ev)
            && sv
                .state
                .get()
                .meeting
                .is_some_and(|meeting| !meeting.is_paused())
        {
            let _ = sv.commands.send(Command::MarkMoment);
            return true;
        }
        let Ok(mut m) = machine.lock() else {
            return false;
        };
        let decision = m.on_event(ev, now_ms());
        if let Some(action) = decision.action {
            let _ = dictation.send(dictation::Input::Action(action));
        }
        decision.swallow
    }))
}

/// ⌃⌥M (the key typing "m" with the current keyboard layout), pressed.
fn is_mark_shortcut(ev: cv_platform_macos::hotkey::KeyEvent) -> bool {
    let m = ev.modifiers;
    ev.kind == cv_platform_macos::hotkey::KeyKind::Down
        && m.control
        && m.option
        && !m.command
        && !m.shift
        && Some(ev.key_code) == cv_platform_macos::paste::key_code_for('m')
}

/// Local date and time for prompts ("2026-11-27 14:05").
pub fn format_date(ms: i64) -> String {
    cv_platform_macos::shell::format_local_datetime(ms)
}

/// Creates an unbounded command channel.
pub fn command_channel() -> (Sender<Command>, Receiver<Command>) {
    unbounded()
}

/// Shows the System Audio Recording prompt and records the answer.
pub(crate) fn request_system_audio(sv: &Services) {
    let sv2 = sv.clone();
    permissions::request_system_audio(move |granted| {
        let p = if granted {
            Permission::Granted
        } else {
            Permission::Denied
        };
        sv2.set_state(|s| s.system_audio_permission = p);
    });
}

/// Transcribes again the kept audio of a failed dictation and stores the text in its History
/// entry (the audio file is then deleted). Runs in the background.
fn retry_dictation(sv: &Services, id: cv_domain::HistoryId) {
    let sv = sv.clone();
    let _ = thread::Builder::new()
        .name("cv-retry".into())
        .spawn(move || {
            let Ok(Some(entry)) = sv.storage.get_history(id) else {
                return;
            };
            let Some(path) = entry.audio_path else {
                return;
            };
            let Ok(samples) = failed::load(std::path::Path::new(&path)) else {
                let _ = sv.storage.forget_history_audio(&path);
                sv.data_changed();
                return;
            };
            let result = sv
                .engine
                .transcribe(samples, engine::Priority::Dictation)
                .recv();
            if let Ok(Ok(words)) = result {
                let raw = cv_transcription::tokenizer::join_words(&words);
                let text = raw.trim();
                if !text.is_empty() && sv.storage.set_history_transcribed(id, text, &raw).is_ok() {
                    let _ = std::fs::remove_file(&path);
                    sv.data_changed();
                }
            }
        });
}
