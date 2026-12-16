//! Contract between the interface and the background services.
//!
//! The UI reads a [`LiveState`] snapshot every frame and sends [`Command`]s. Services update
//! the snapshot and ask for a repaint. Simple record edits (history, vocabulary, prompts)
//! go straight to storage from the UI; everything that runs long or touches hardware is a
//! command.

use std::sync::{Arc, RwLock};

use crate::ids::{MeetingId, PromptId};
use crate::settings::{Hotkey, Settings};

/// Download / readiness of the Parakeet Ultra model.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ModelState {
    /// Not checked yet (startup).
    #[default]
    Unknown,
    Missing,
    Downloading {
        downloaded: u64,
        total: u64,
    },
    Verifying,
    /// Files present, loading into the Neural Engine.
    Loading,
    Ready,
    Failed(ModelFailure),
}

/// Why the model is not usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFailure {
    Offline,
    DiskFull { needed_mb: u64, available_mb: u64 },
    Corrupted,
    LoadFailed,
    Other,
}

/// State of the push-to-talk dictation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum DictationPhase {
    #[default]
    Idle,
    Recording {
        since_ms: u64,
    },
    Transcribing,
}

/// Result shown briefly in the pill after a dictation.
#[derive(Debug, Clone, PartialEq)]
pub enum DictationNotice {
    Pasted,
    /// Text is on the clipboard but was not pasted (reason as an i18n key suffix).
    CopiedOnly(CopyReason),
    Cancelled,
    NothingHeard,
    Failed(FailureKind),
}

/// Why a dictation was copied instead of pasted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyReason {
    Setting,
    NoAccessibility,
    AppChanged,
    NoTarget,
    PasteboardBusy,
}

/// Generic failure categories for user messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Microphone,
    MicrophonePermission,
    ModelNotReady,
    Transcription,
    Storage,
    AiOffline,
    AiAuth,
    AiModelNotFound,
    AiRateLimited,
    AiOther,
    /// The provider account has no credit or billing is not set up.
    AiBilling,
    /// The model declined the request.
    AiRefused,
    /// No API key is saved for the provider.
    AiNoKey,
    /// Another AI request was running.
    AiBusy,
}

impl FailureKind {
    /// AI failures as stored with a meeting whose summary could not be written.
    const AI_KEYS: [(Self, &'static str); 9] = [
        (Self::AiOffline, "offline"),
        (Self::AiAuth, "auth"),
        (Self::AiModelNotFound, "model_not_found"),
        (Self::AiRateLimited, "rate_limited"),
        (Self::AiOther, "other"),
        (Self::AiBilling, "billing"),
        (Self::AiRefused, "refused"),
        (Self::AiNoKey, "no_key"),
        (Self::AiBusy, "busy"),
    ];

    /// Stable key of an AI failure ("other" for the rest).
    pub fn ai_key(self) -> &'static str {
        Self::AI_KEYS
            .iter()
            .find(|(k, _)| *k == self)
            .map_or("other", |(_, key)| key)
    }

    /// The AI failure of a stored key (unknown keys read as `AiOther`).
    pub fn from_ai_key(key: &str) -> Self {
        Self::AI_KEYS
            .iter()
            .find(|(_, k)| *k == key)
            .map_or(Self::AiOther, |(kind, _)| *kind)
    }
}

/// Download of a speech model other than the one in use (Settings › Transcription).
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogDownload {
    pub model: crate::settings::TranscriptionModel,
    pub downloaded: u64,
    pub total: u64,
    pub failure: Option<ModelFailure>,
}

/// An audio or video file being transcribed into a meeting.
#[derive(Debug, Clone, PartialEq)]
pub struct FileJob {
    pub meeting: MeetingId,
    /// File name shown to the user.
    pub name: String,
    /// 0–1.
    pub progress: f32,
    /// The file could not be read or transcribed.
    pub failed: bool,
}

/// A meeting currently being recorded.
/// A meeting being transcribed again from its recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Retranscription {
    pub meeting: MeetingId,
    /// 0 to 1.
    pub progress: f32,
    /// Finishing a meeting the app could not finish last time (crash, quit, Mac turned off).
    pub recovering: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveMeeting {
    pub id: MeetingId,
    pub started_at_ms: u64,
    pub mic_muted: bool,
    /// The microphone stopped (unplugged, Bluetooth gone…); the meeting tries to get it back.
    pub mic_lost: bool,
    /// Segments waiting for transcription.
    pub pending_segments: usize,
    pub capturing_system_audio: bool,
    /// Time spent in finished pauses.
    pub paused_ms: u64,
    /// When the current pause began (nothing is recorded until "Resume").
    pub paused_since_ms: Option<u64>,
    /// The current pause was made by the Mac going to sleep.
    pub paused_by_sleep: bool,
    /// When the pill's "Resume" offer was dismissed (✕) during the current pause.
    pub resume_offer_hidden_at: Option<u64>,
}

impl LiveMeeting {
    /// Whether the meeting is paused.
    pub fn is_paused(&self) -> bool {
        self.paused_since_ms.is_some()
    }

    /// How long the pill waits before offering again to resume a paused meeting.
    pub const PAUSE_REMINDER_MS: u64 = 3 * 3_600_000;

    /// Whether the pill offers to resume the paused meeting at `now_ms`: from the start of the
    /// pause until dismissed, then again every [`Self::PAUSE_REMINDER_MS`] of pause.
    pub fn offers_resume(&self, now_ms: u64) -> bool {
        let Some(since) = self.paused_since_ms else {
            return false;
        };
        let reminders = now_ms.saturating_sub(since) / Self::PAUSE_REMINDER_MS;
        let last_due = since + reminders * Self::PAUSE_REMINDER_MS;
        self.resume_offer_hidden_at
            .is_none_or(|hidden| hidden < since || (reminders > 0 && hidden < last_due))
    }

    /// Recorded time at `now_ms`: pauses do not count.
    pub fn elapsed_ms(&self, now_ms: u64) -> u64 {
        let current_pause = self
            .paused_since_ms
            .map_or(0, |since| now_ms.saturating_sub(since));
        now_ms
            .saturating_sub(self.started_at_ms)
            .saturating_sub(self.paused_ms)
            .saturating_sub(current_pause)
    }
}

/// Something the user must know about a meeting, shown for a moment in the pill and the main
/// window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingAlert {
    /// No meeting was started: the speech model is not ready (not downloaded, or failed).
    ModelNotReady,
    /// The microphone stopped during the meeting.
    MicLost,
    /// The microphone works again.
    MicBack,
    /// The sound of the meeting cannot be kept any more (disk full…); the transcript goes on.
    AudioNotSaved,
    /// Passages that could not be transcribed (the recording, if kept, still has them).
    PartsMissed(u32),
    /// The summary of a meeting could not be written (the meeting shows why, with "Retry").
    SummaryFailed,
    /// A moment was marked important.
    Marked,
}

impl MeetingAlert {
    /// Whether the alert reports a problem (red dot in the pill).
    pub fn is_error(self) -> bool {
        !matches!(self, Self::MicBack | Self::Marked)
    }
}

/// A long AI task (summary, merge) in progress or finished.
#[derive(Debug, Clone, PartialEq)]
pub enum AiTask {
    Summarizing {
        meeting: MeetingId,
        partial: String,
    },
    Merging {
        partial: String,
    },
    /// Answering a chat question about a meeting.
    Answering {
        meeting: MeetingId,
        partial: String,
    },
    /// Answering a question about all meetings.
    AnsweringAll {
        partial: String,
    },
    /// The answer about all meetings is saved.
    AllAnswered,
    Done {
        meeting: MeetingId,
    },
    Failed {
        kind: FailureKind,
    },
}

/// Permission state as shown in onboarding and settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Permission {
    #[default]
    Unknown,
    Granted,
    Denied,
    NotAsked,
}

/// Updater status for Settings › General.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpdateStatus {
    pub available: bool,
    pub checking: bool,
    /// Unix ms of the last check, if any.
    pub last_check_ms: Option<u64>,
    /// An update is downloaded and waits for the current activity to end.
    pub waiting_for_idle: bool,
}

/// Everything the UI needs to draw live state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LiveState {
    pub model: ModelState,
    pub dictation: DictationPhase,
    pub input_level: f32,
    /// Words recognised so far in the dictation being recorded (live preview).
    pub dictation_preview: String,
    /// Live audio level of the recording meeting (microphone and system audio), 0–1.
    pub meeting_level: f32,
    /// File being transcribed (Meetings › Transcribe a file).
    pub file_job: Option<FileJob>,
    /// A meeting being transcribed again from its recording (one at a time).
    pub retranscription: Option<Retranscription>,
    /// A transcription of a meeting's recording failed (shown once by the meeting view).
    pub retranscription_failed: Option<MeetingId>,
    /// Speech models fully downloaded on this Mac.
    pub installed_models: Vec<crate::settings::TranscriptionModel>,
    /// A speech model downloading in the background (the one in use keeps working).
    pub catalog_download: Option<CatalogDownload>,
    /// A call seems to have started: the pill offers to record it. The name of the call app
    /// ("Zoom"), empty for a call in a browser.
    pub call_suggestion: Option<String>,
    pub notice: Option<(DictationNotice, u64)>,
    /// The last meeting alert and when it was raised (Unix ms).
    pub meeting_alert: Option<(MeetingAlert, u64)>,
    /// Quit was asked while a meeting records: the main window asks for confirmation.
    pub quit_confirm: bool,
    pub meeting: Option<LiveMeeting>,
    pub ai: Option<AiTask>,
    pub mic_permission: Permission,
    pub accessibility_permission: Permission,
    /// System Audio Recording: without it, meetings only hear the microphone.
    pub system_audio_permission: Permission,
    pub hotkey_active: bool,
    pub update: UpdateStatus,
    /// Bumped whenever stored data changed in the background (new history entry, segment…),
    /// so views can reload their lists.
    pub data_version: u64,
    /// Ask the UI to show a given screen (e.g. the pill was clicked during a meeting).
    pub focus_request: Option<(FocusTarget, u64)>,
    /// Progress of learning the user's voice, 0–1 (1: known).
    pub my_voice: f32,
    /// Recording a new dictation shortcut (Settings › Dictation).
    pub shortcut_capture: ShortcutCapture,
    /// Models offered by an AI provider (Settings › Meetings), loaded on request.
    pub ai_models: AiModels,
    /// Which providers have an API key stored in the Keychain.
    pub api_keys: ApiKeysPresent,
    /// Short technical detail of the last AI error (the provider's own message), if any.
    pub ai_error_detail: Option<String>,
    /// Result of "Test the provider": `Some(None)` while running.
    pub ai_test: Option<Option<Result<(), FailureKind>>>,
}

/// Model list of one provider.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum AiModels {
    #[default]
    Idle,
    Loading(crate::settings::ProviderKind),
    Loaded(crate::settings::ProviderKind, Vec<String>),
    Failed(crate::settings::ProviderKind, FailureKind),
}

/// Whether an API key is stored for each provider that needs one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ApiKeysPresent {
    pub anthropic: bool,
    pub openai: bool,
    pub mistral: bool,
    pub openai_compatible: bool,
}

impl ApiKeysPresent {
    pub fn get(&self, p: crate::settings::ProviderKind) -> bool {
        use crate::settings::ProviderKind as P;
        match p {
            P::Anthropic => self.anthropic,
            P::OpenAi => self.openai,
            P::Mistral => self.mistral,
            P::OpenAiCompatible => self.openai_compatible,
            P::Ollama => true,
        }
    }

    pub fn set(&mut self, p: crate::settings::ProviderKind, present: bool) {
        use crate::settings::ProviderKind as P;
        match p {
            P::Anthropic => self.anthropic = present,
            P::OpenAi => self.openai = present,
            P::Mistral => self.mistral = present,
            P::OpenAiCompatible => self.openai_compatible = present,
            P::Ollama => {}
        }
    }
}

/// Progress of "record a new shortcut".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShortcutCapture {
    #[default]
    Idle,
    /// Waiting for the user to press the combination (Esc cancels).
    Listening,
    /// The combination the user pressed (not saved yet: the UI saves it in the settings).
    Captured(Hotkey),
    Rejected(ShortcutRejection),
}

/// Why a pressed combination cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutRejection {
    /// A plain letter, digit or symbol without ⌘ ⌥ ⌃ fn would block normal typing.
    NeedsModifier,
    /// Used by macOS (e.g. ⌘ Space, ⌘ Tab, ⌘ Q).
    Reserved,
    /// The keyboard cannot be read without the Accessibility permission.
    NoAccessibility,
}

/// Screens the services can ask the UI to bring forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    /// Show the main window as it was.
    Main,
    /// Open that meeting in the main window.
    MeetingWindow(MeetingId),
    /// Show the floating panel of the recording meeting again (without the main window).
    MeetingPanel(MeetingId),
    MeetingList,
    Onboarding,
}

/// Shared snapshot handle.
#[derive(Debug, Clone, Default)]
pub struct SharedState(Arc<RwLock<LiveState>>);

impl SharedState {
    /// Copy of the current state (cheap enough per frame).
    pub fn get(&self) -> LiveState {
        self.0.read().map(|s| s.clone()).unwrap_or_default()
    }

    /// Updates the state in place.
    pub fn update(&self, f: impl FnOnce(&mut LiveState)) {
        if let Ok(mut s) = self.0.write() {
            f(&mut s);
        }
    }
}

/// Requests from the UI (or the menu bar) to the services.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    StartModelDownload,
    CancelModelDownload,
    RequestMicrophone,
    RequestAccessibility,
    /// Show the macOS prompt for System Audio Recording.
    RequestSystemAudio,
    OpenPrivacyPane(PrivacyPaneId),
    /// Start or stop a dictation from a button (same as the shortcut in toggle mode).
    ToggleDictation,
    /// Listen for the next key combination to use as the dictation shortcut.
    StartShortcutCapture,
    CancelShortcutCapture,
    /// Finish the current dictation (the pill's ✓).
    StopDictation,
    /// Cancel the current dictation (the pill's ✕).
    CancelDictation,
    StartMeeting,
    /// Only sent by the Stop button of a meeting view.
    StopMeeting,
    /// The Mac is going to sleep: pause the meeting if it records (the pill offers to resume).
    PauseMeetingForSleep,
    /// Mark the current moment of the recording meeting as important (button or ⌃⌥M).
    MarkMoment,
    DeleteMark(crate::ids::MarkId),
    SetMeetingMicMuted(bool),
    /// Pause (`true`) or resume the meeting: while paused the microphone and the system audio
    /// are released and nothing is recorded, but the meeting stays open.
    SetMeetingPaused(bool),
    Summarize {
        meeting: MeetingId,
        prompt: Option<PromptId>,
    },
    Merge {
        meetings: Vec<MeetingId>,
        prompt: Option<PromptId>,
        title: String,
    },
    /// Ask the AI a question about one meeting (Chat tab).
    AskMeeting {
        meeting: MeetingId,
        question: String,
    },
    /// Erase the chat of a meeting.
    ClearMeetingChat(MeetingId),
    /// Ask the AI a question about all meetings.
    AskAllMeetings(String),
    /// Erase the chat about all meetings.
    ClearAllMeetingsChat,
    /// Transcribe again a dictation whose audio was kept after a failure.
    RetryDictation(crate::HistoryId),
    /// Download a speech model in the background (Settings › Transcription).
    DownloadModel(crate::settings::TranscriptionModel),
    /// The speech model setting changed: load the chosen model.
    ReloadModel,
    /// Delete a downloaded speech model that is not in use.
    DeleteModel(crate::settings::TranscriptionModel),
    /// "Not now" on the call suggestion.
    DismissCallSuggestion,
    /// Transcribe an audio or video file into a new meeting.
    TranscribeFile(std::path::PathBuf),
    /// Transcribes a meeting again from its kept recording (replaces its lines).
    RetranscribeMeeting(MeetingId),
    /// Erase what was learnt of the user's voice.
    ForgetMyVoice,
    /// Stop the file transcription (what is done so far is kept), or dismiss its error.
    CancelFileJob,
    CancelAi,
    TestAiProvider,
    /// Settings were edited and saved; services re-read what they need.
    SettingsChanged(Box<Settings>),
    /// API key of a provider (stored in the Keychain, never in settings); `None` removes it.
    SetApiKey {
        provider: crate::settings::ProviderKind,
        key: Option<String>,
    },
    /// Load the list of models a provider offers (needs its key, or Ollama running).
    ListAiModels(crate::settings::ProviderKind),
    CheckForUpdates,
    /// Quit and reopen the app (macOS re-reads permissions at launch).
    Relaunch,
    /// Quit (asks first while a meeting records).
    Quit,
    /// Answer to "a meeting is recording, quit?": `true` stops the meeting, keeps what was
    /// recorded, then quits.
    ConfirmQuit(bool),
}

/// System Settings panes the UI can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyPaneId {
    Microphone,
    Accessibility,
    AudioCapture,
}

/// Sends commands to the services.
pub type CommandSender = crossbeam_channel::Sender<Command>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_failures_are_stored_by_key() {
        for (kind, _) in FailureKind::AI_KEYS {
            assert_eq!(FailureKind::from_ai_key(kind.ai_key()), kind);
        }
        assert_eq!(FailureKind::from_ai_key("later"), FailureKind::AiOther);
        assert_eq!(FailureKind::Storage.ai_key(), "other");
    }

    #[test]
    fn pauses_do_not_count_in_the_elapsed_time() {
        let mut m = LiveMeeting {
            id: MeetingId(1),
            started_at_ms: 1_000,
            mic_muted: false,
            mic_lost: false,
            pending_segments: 0,
            capturing_system_audio: false,
            paused_ms: 0,
            paused_since_ms: None,
            paused_by_sleep: false,
            resume_offer_hidden_at: None,
        };
        assert_eq!(m.elapsed_ms(61_000), 60_000);
        m.paused_since_ms = Some(61_000);
        assert!(m.is_paused());
        assert_eq!(m.elapsed_ms(3_661_000), 60_000);
        m.paused_since_ms = None;
        m.paused_ms = 3_600_000;
        assert_eq!(m.elapsed_ms(3_671_000), 70_000);
    }

    #[test]
    fn the_resume_offer_comes_back_every_three_hours() {
        const H: u64 = 3_600_000;
        let mut m = LiveMeeting {
            id: MeetingId(1),
            started_at_ms: 0,
            mic_muted: false,
            mic_lost: false,
            pending_segments: 0,
            capturing_system_audio: false,
            paused_ms: 0,
            paused_since_ms: None,
            paused_by_sleep: false,
            resume_offer_hidden_at: None,
        };
        assert!(!m.offers_resume(H));
        m.paused_since_ms = Some(H);
        assert!(m.offers_resume(H + 1));
        m.resume_offer_hidden_at = Some(H + 60_000);
        assert!(!m.offers_resume(2 * H));
        assert!(
            m.offers_resume(4 * H),
            "three hours of pause: offered again"
        );
        m.resume_offer_hidden_at = Some(4 * H + 1);
        assert!(!m.offers_resume(6 * H));
        assert!(m.offers_resume(7 * H));
        // A dismissal from an earlier pause does not hide a new one.
        m.paused_since_ms = Some(8 * H);
        assert!(m.offers_resume(8 * H + 1));
    }
}
