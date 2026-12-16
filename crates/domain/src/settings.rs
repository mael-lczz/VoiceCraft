//! `settings.json` model. Every struct tolerates missing and unknown fields.
//! No secrets are stored here (API keys live in the Keychain).

use crate::ids::PromptId;
use serde::{Deserialize, Serialize};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    System,
    En,
    Fr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Size of the whole interface (Settings › General; ⌘+ / ⌘− / ⌘0).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiScale {
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl UiScale {
    pub const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::ExtraLarge];

    /// How much bigger than the designed size everything is drawn.
    pub fn factor(self) -> f32 {
        match self {
            Self::Small => 0.9,
            Self::Medium => 1.0,
            Self::Large => 1.12,
            Self::ExtraLarge => 1.25,
        }
    }

    /// The next size up (`true`) or down, staying within the list.
    #[must_use]
    pub fn step(self, bigger: bool) -> Self {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(1);
        let j = if bigger {
            (i + 1).min(Self::ALL.len() - 1)
        } else {
            i.saturating_sub(1)
        };
        Self::ALL[j]
    }
}

/// Modifier keys of a shortcut.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    pub option: bool,
    pub command: bool,
    pub control: bool,
    pub shift: bool,
    pub function: bool,
}

/// Global shortcut: macOS virtual key code plus modifiers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkey {
    pub key_code: u16,
    pub modifiers: Modifiers,
}

impl Default for Hotkey {
    /// The right Option key alone: hold to talk, double tap for a continuous dictation.
    /// (⌥ Space was taken by other apps on many Macs.)
    fn default() -> Self {
        Self {
            key_code: 61,
            modifiers: Modifiers::default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyMode {
    HoldOrTap,
    /// Hold to talk; double tap for a continuous dictation, ended by the next press.
    #[default]
    HoldOnly,
    Toggle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputSensitivity {
    #[default]
    Normal,
    Low,
    Off,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DictationSettings {
    pub hotkey: Hotkey,
    pub mode: HotkeyMode,
    pub microphone_uid: Option<String>,
    pub sensitivity: InputSensitivity,
    pub sounds_enabled: bool,
    pub sound_volume: f32,
    pub add_space_after_paste: bool,
    pub copy_only: bool,
    pub light_cleanup: bool,
    pub voice_commands: bool,
    pub max_duration_secs: u32,
    pub dictation_languages: Vec<String>,
    /// Show the small resting pill at the bottom of the screen when nothing is recording.
    pub show_resting_pill: bool,
    /// Write spelled-out numbers as digits (French, English).
    pub numbers_to_digits: bool,
    /// Let the AI provider tidy the dictation (fillers, repetitions, punctuation, style).
    pub ai_cleanup: bool,
    /// Writing style used by the AI clean-up, per kind of app.
    pub app_styles: AppStyles,
    /// Press Enter after pasting.
    pub press_enter: PressEnter,
    /// Lower the Mac's output volume while dictating (never during a meeting).
    pub lower_volume: bool,
    /// Show the words recognised so far in the pill while dictating.
    pub live_preview: bool,
    /// Where the pill sits at the bottom of the screen.
    pub pill_position: PillPosition,
}

/// Where the recording pill sits at the bottom of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PillPosition {
    Left,
    #[default]
    Center,
    Right,
}

impl PillPosition {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];
}

/// Kind of app the dictation goes to, from its bundle identifier.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppCategory {
    Email,
    Chat,
    Notes,
    Code,
    Other,
}

impl AppCategory {
    pub const ALL: [Self; 5] = [
        Self::Email,
        Self::Chat,
        Self::Notes,
        Self::Code,
        Self::Other,
    ];

    /// Category of an app from its bundle identifier.
    pub fn from_bundle_id(bundle_id: &str) -> Self {
        let id = bundle_id.to_ascii_lowercase();
        let any = |list: &[&str]| {
            list.iter()
                .any(|x| id == *x || id.starts_with(&format!("{x}.")))
        };
        if any(&[
            "com.apple.mail",
            "com.microsoft.outlook",
            "com.readdle.smartemail-mac",
            "com.superhuman.electron",
            "it.bloop.airmail2",
            "com.mimestream.mimestream",
            "com.freron.mailmate",
            "com.google.gmail",
        ]) {
            Self::Email
        } else if any(&[
            "com.apple.mobilesms",
            "com.tinyspeck.slackmacgap",
            "com.hnc.discord",
            "net.whatsapp.whatsapp",
            "desktop.whatsapp",
            "ru.keepcoder.telegram",
            "org.telegram.desktop",
            "com.microsoft.teams2",
            "com.microsoft.teams",
            "org.whispersystems.signal-desktop",
            "com.facebook.archon",
            "com.skype.skype",
        ]) {
            Self::Chat
        } else if any(&[
            "com.apple.notes",
            "com.apple.iwork.pages",
            "com.microsoft.word",
            "notion.id",
            "md.obsidian",
            "com.agiletortoise.drafts-osx",
            "net.shinyfrog.bear",
            "com.ulyssesapp.mac",
            "com.apple.textedit",
            "com.craft.craft",
            "com.google.chrome.app",
        ]) {
            Self::Notes
        } else if any(&[
            "com.microsoft.vscode",
            "com.todesktop.230313mzl4w4u92",
            "dev.zed.zed",
            "com.apple.dt.xcode",
            "com.jetbrains",
            "com.sublimetext.4",
            "com.apple.terminal",
            "com.googlecode.iterm2",
            "dev.warp.warp-stable",
            "com.mitchellh.ghostty",
            "com.anthropic.claudefordesktop",
        ]) {
            Self::Code
        } else {
            Self::Other
        }
    }
}

/// Tone the AI clean-up aims for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WritingStyle {
    /// Keep the speaker's own tone; only tidy.
    #[default]
    Natural,
    Formal,
    Casual,
}

/// Writing style per kind of app.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppStyles {
    pub email: WritingStyle,
    pub chat: WritingStyle,
    pub notes: WritingStyle,
    pub code: WritingStyle,
    pub other: WritingStyle,
}

impl Default for AppStyles {
    fn default() -> Self {
        Self {
            email: WritingStyle::Formal,
            chat: WritingStyle::Casual,
            notes: WritingStyle::Natural,
            code: WritingStyle::Natural,
            other: WritingStyle::Natural,
        }
    }
}

impl AppStyles {
    pub fn get(&self, category: AppCategory) -> WritingStyle {
        match category {
            AppCategory::Email => self.email,
            AppCategory::Chat => self.chat,
            AppCategory::Notes => self.notes,
            AppCategory::Code => self.code,
            AppCategory::Other => self.other,
        }
    }

    pub fn set(&mut self, category: AppCategory, style: WritingStyle) {
        match category {
            AppCategory::Email => self.email = style,
            AppCategory::Chat => self.chat = style,
            AppCategory::Notes => self.notes = style,
            AppCategory::Code => self.code = style,
            AppCategory::Other => self.other = style,
        }
    }
}

/// When to press Enter after pasting a dictation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PressEnter {
    #[default]
    Never,
    /// Only in messaging apps (sends the message).
    ChatApps,
    Always,
}

impl PressEnter {
    pub fn applies_to(self, category: AppCategory) -> bool {
        match self {
            Self::Never => false,
            Self::ChatApps => category == AppCategory::Chat,
            Self::Always => true,
        }
    }
}

impl Default for DictationSettings {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            mode: HotkeyMode::default(),
            microphone_uid: None,
            sensitivity: InputSensitivity::default(),
            sounds_enabled: true,
            sound_volume: 0.6,
            add_space_after_paste: true,
            copy_only: false,
            light_cleanup: true,
            // English words like "period" or "comma" would turn into punctuation mid-sentence.
            voice_commands: false,
            max_duration_secs: 600,
            dictation_languages: vec!["fr".to_owned(), "en".to_owned()],
            show_resting_pill: true,
            numbers_to_digits: true,
            ai_cleanup: false,
            app_styles: AppStyles::default(),
            press_enter: PressEnter::default(),
            lower_volume: true,
            live_preview: true,
            pill_position: PillPosition::Center,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryLanguage {
    #[default]
    SameAsMeeting,
    Code(String),
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MeetingSettings {
    pub capture_system_audio: bool,
    pub summary_prompt_id: Option<PromptId>,
    pub summary_language: SummaryLanguage,
    pub merge_prompt_id: Option<PromptId>,
    /// Questions offered in a meeting's Chat tab; `None` = the built-in ones (in the interface
    /// language).
    pub chat_suggestions: Option<Vec<String>>,
    /// Offer to record when a call seems to start (microphone used by a call app).
    pub detect_calls: bool,
    /// Tell the other participants apart ("Person 1", "Person 2"…) in meetings.
    pub identify_speakers: bool,
    /// Keep the audio of meetings on this Mac (stereo, microphone left, system audio right).
    pub keep_audio: bool,
    /// Recordings older than this many days are deleted; `None` = keep until deleted by hand.
    pub audio_retention_days: Option<u32>,
    /// Write the summary by itself when a meeting (or a transcribed file) is finished, with the
    /// AI provider of the settings. Nothing is sent to an online service before the user agreed
    /// to that very service (`auto_summary_consent`, see [`Settings::auto_summary`]).
    pub auto_summary: bool,
    /// Online service the user agreed to send transcripts to automatically (a value of
    /// [`AiSettings::online_service`]); choosing another service asks again.
    pub auto_summary_consent: Option<String>,
    /// Learn the user's voice from their dictations (on this Mac), to tell them from the other
    /// people the microphone hears. Off for new installations (0.5), but a settings file written
    /// before the setting existed keeps the old behaviour (on).
    #[serde(default = "on")]
    pub learn_my_voice: bool,
    /// Show the floating panel by itself when a meeting starts. Off: a click on the pill shows it.
    pub open_panel: bool,
}

fn on() -> bool {
    true
}

/// Retention periods offered in the settings (`None` = forever).
pub const AUDIO_RETENTION_CHOICES: [Option<u32>; 4] = [None, Some(7), Some(30), Some(90)];

/// Most questions offered in the Chat tab.
pub const MAX_CHAT_SUGGESTIONS: usize = 6;

impl Default for MeetingSettings {
    fn default() -> Self {
        Self {
            capture_system_audio: true,
            summary_prompt_id: None,
            summary_language: SummaryLanguage::default(),
            merge_prompt_id: None,
            chat_suggestions: None,
            detect_calls: true,
            identify_speakers: true,
            keep_audio: true,
            audio_retention_days: None,
            auto_summary: true,
            auto_summary_consent: None,
            // A voice print is personal: learnt only once the user asks for it.
            learn_my_voice: false,
            open_panel: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    Ollama,
    /// Any other service speaking the OpenAI chat-completions protocol (URL + model + key).
    OpenAiCompatible,
    /// Claude (Anthropic API).
    Anthropic,
    /// ChatGPT models (OpenAI API).
    OpenAi,
    /// Mistral AI.
    Mistral,
}

impl ProviderKind {
    /// Keychain account holding this provider's API key (`None` for local Ollama).
    pub fn keychain_account(self) -> Option<&'static str> {
        match self {
            Self::Ollama => None,
            Self::OpenAiCompatible => Some("openai-compatible"),
            Self::Anthropic => Some("anthropic"),
            Self::OpenAi => Some("openai"),
            Self::Mistral => Some("mistral"),
        }
    }

    /// Providers that need an API key.
    pub const WITH_KEYS: [Self; 4] = [
        Self::Anthropic,
        Self::OpenAi,
        Self::Mistral,
        Self::OpenAiCompatible,
    ];
}

/// Jobs that can each use their own model of the chosen provider.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiJob {
    /// Tidying a dictation.
    Dictation,
    /// Meeting summaries and merges.
    Summary,
    /// Questions about meetings (chat).
    Chat,
}

impl AiJob {
    pub const ALL: [Self; 3] = [Self::Dictation, Self::Summary, Self::Chat];
}

/// The model of each job; an empty name means the provider's main model.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskModels {
    pub dictation: String,
    pub summary: String,
    pub chat: String,
}

impl TaskModels {
    pub fn get(&self, job: AiJob) -> &str {
        match job {
            AiJob::Dictation => &self.dictation,
            AiJob::Summary => &self.summary,
            AiJob::Chat => &self.chat,
        }
    }

    pub fn get_mut(&mut self, job: AiJob) -> &mut String {
        match job {
            AiJob::Dictation => &mut self.dictation,
            AiJob::Summary => &mut self.summary,
            AiJob::Chat => &mut self.chat,
        }
    }
}

/// A hosted provider where the user only picks a model and pastes an API key.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudSettings {
    pub model: String,
    /// Models chosen for some jobs (Settings › AI and MCP).
    pub tasks: TaskModels,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OllamaSettings {
    pub base_url: String,
    pub model: String,
    pub tasks: TaskModels,
}

impl Default for OllamaSettings {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:11434".to_owned(),
            model: String::new(),
            tasks: TaskModels::default(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenAiSettings {
    pub base_url: String,
    pub model: String,
    /// Keychain account holding the API key (the key itself is never stored here).
    pub keychain_account: String,
    pub tasks: TaskModels,
}

impl Default for OpenAiSettings {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            model: String::new(),
            keychain_account: "openai-compatible".to_owned(),
            tasks: TaskModels::default(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub provider: ProviderKind,
    pub ollama: OllamaSettings,
    /// "Other OpenAI-compatible service".
    pub openai: OpenAiSettings,
    pub anthropic: CloudSettings,
    pub openai_cloud: CloudSettings,
    pub mistral: CloudSettings,
    /// Give the words of Vocabulary to the AI with summaries, merges and questions, so names
    /// and terms are spelt right.
    pub share_vocabulary: bool,
}

/// Default Claude model offered for summaries.
pub const DEFAULT_ANTHROPIC_MODEL: &str = "claude-opus-5-5";
/// Default Mistral model offered for summaries.
pub const DEFAULT_MISTRAL_MODEL: &str = "mistral-medium-latest";

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: ProviderKind::default(),
            ollama: OllamaSettings::default(),
            openai: OpenAiSettings::default(),
            anthropic: CloudSettings {
                model: DEFAULT_ANTHROPIC_MODEL.to_owned(),
                tasks: TaskModels::default(),
            },
            // OpenAI model names change often: the user picks one from the live list.
            openai_cloud: CloudSettings::default(),
            mistral: CloudSettings {
                model: DEFAULT_MISTRAL_MODEL.to_owned(),
                tasks: TaskModels::default(),
            },
            share_vocabulary: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Retention {
    #[default]
    Forever,
    Last100,
    Days3,
    Weeks2,
    Months3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    pub enabled: bool,
    pub retention: Retention,
    /// What happens to the statistics of deleted dictations and meetings.
    pub deleted_stats: DeletedStats,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            retention: Retention::default(),
            deleted_stats: DeletedStats::default(),
        }
    }
}

/// Statistics of deleted dictations and meetings: ask at each deletion, or a remembered answer
/// ("Don't ask again").
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeletedStats {
    #[default]
    Ask,
    Keep,
    Erase,
}

impl DeletedStats {
    /// Whether automatic deletions (history retention) keep the statistics: yes unless the user
    /// chose to always erase them.
    pub fn keep_when_automatic(self) -> bool {
        self != Self::Erase
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    pub auto_check: bool,
    pub auto_install: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            auto_install: false,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub ui_language: UiLanguage,
    pub theme: Theme,
    /// Size of the interface.
    pub ui_scale: UiScale,
    pub dictation: DictationSettings,
    pub meetings: MeetingSettings,
    pub ai: AiSettings,
    pub history: HistorySettings,
    pub updates: UpdateSettings,
    pub onboarding_done: bool,
    /// The user's first name: shown instead of "Me" in meetings and given to the AI.
    pub user_name: String,
    /// Speech recognition model (open-source Parakeet models only).
    pub transcription_model: TranscriptionModel,
    /// Show VoiceCraft in the Dock (otherwise only in the menu bar).
    pub show_in_dock: bool,
    /// Other apps reading VoiceCraft through MCP (Settings › MCP).
    pub mcp: McpSettings,
}

/// Access of AI apps (Claude, ChatGPT…) to VoiceCraft through the Model Context Protocol. Read
/// only, off until the user turns it on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct McpSettings {
    /// Meetings (titles, summaries, notes, transcripts) can be read.
    pub enabled: bool,
    /// The dictation history can be read too.
    pub share_dictations: bool,
}

/// Open-source speech recognition models VoiceCraft can run (Core ML, on the Mac).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionModel {
    /// Parakeet TDT 0.6B v3 post-trained by Moondream (best accuracy).
    #[default]
    ParakeetUltra,
    /// NVIDIA's original Parakeet TDT 0.6B v3 (lighter).
    ParakeetV3,
}

impl TranscriptionModel {
    pub const ALL: [Self; 2] = [Self::ParakeetUltra, Self::ParakeetV3];

    /// Folder / catalog id (matches `cv_models::ModelSpec::id`).
    pub fn id(self) -> &'static str {
        match self {
            Self::ParakeetUltra => "parakeet-ultra",
            Self::ParakeetV3 => "parakeet-tdt-v3",
        }
    }
}

/// What happens to the automatic summary of a finished meeting.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AutoSummary {
    Off,
    /// The transcript would go to this online service, which the user has not agreed to yet.
    NeedsConsent(String),
    /// Allowed: the text stays on this Mac, or the user agreed to the service.
    Allowed,
}

impl AiSettings {
    /// Main model of a provider.
    pub fn model(&self, kind: ProviderKind) -> &str {
        match kind {
            ProviderKind::Anthropic => &self.anthropic.model,
            ProviderKind::OpenAi => &self.openai_cloud.model,
            ProviderKind::Mistral => &self.mistral.model,
            ProviderKind::Ollama => &self.ollama.model,
            ProviderKind::OpenAiCompatible => &self.openai.model,
        }
    }

    pub fn model_mut(&mut self, kind: ProviderKind) -> &mut String {
        match kind {
            ProviderKind::Anthropic => &mut self.anthropic.model,
            ProviderKind::OpenAi => &mut self.openai_cloud.model,
            ProviderKind::Mistral => &mut self.mistral.model,
            ProviderKind::Ollama => &mut self.ollama.model,
            ProviderKind::OpenAiCompatible => &mut self.openai.model,
        }
    }

    /// Models chosen per job for a provider.
    pub fn task_models(&self, kind: ProviderKind) -> &TaskModels {
        match kind {
            ProviderKind::Anthropic => &self.anthropic.tasks,
            ProviderKind::OpenAi => &self.openai_cloud.tasks,
            ProviderKind::Mistral => &self.mistral.tasks,
            ProviderKind::Ollama => &self.ollama.tasks,
            ProviderKind::OpenAiCompatible => &self.openai.tasks,
        }
    }

    pub fn task_models_mut(&mut self, kind: ProviderKind) -> &mut TaskModels {
        match kind {
            ProviderKind::Anthropic => &mut self.anthropic.tasks,
            ProviderKind::OpenAi => &mut self.openai_cloud.tasks,
            ProviderKind::Mistral => &mut self.mistral.tasks,
            ProviderKind::Ollama => &mut self.ollama.tasks,
            ProviderKind::OpenAiCompatible => &mut self.openai.tasks,
        }
    }

    /// The model the current provider uses for `job`: the one chosen for it, else the main one.
    pub fn model_for(&self, job: AiJob) -> &str {
        let chosen = self.task_models(self.provider).get(job).trim();
        if chosen.is_empty() {
            self.model(self.provider)
        } else {
            chosen
        }
    }

    /// These settings with the main model of the current provider replaced by the one chosen
    /// for `job`.
    pub fn for_job(&self, job: AiJob) -> Self {
        let mut ai = self.clone();
        let model = self.model_for(job).to_owned();
        *ai.model_mut(self.provider) = model;
        ai
    }

    /// The online service that receives the text with the current provider (a provider name or
    /// the host of an address); `None` when the text stays on this Mac.
    pub fn online_service(&self) -> Option<String> {
        let remote = |url: &str| (!is_this_mac(url)).then(|| host_of(url));
        match self.provider {
            ProviderKind::Anthropic => Some("Claude (Anthropic)".into()),
            ProviderKind::OpenAi => Some("ChatGPT (OpenAI)".into()),
            ProviderKind::Mistral => Some("Mistral".into()),
            ProviderKind::Ollama => remote(&self.ollama.base_url),
            ProviderKind::OpenAiCompatible => remote(&self.openai.base_url),
        }
    }
}

/// Host and port of an address ("https://me@api.example.com:8080/v1" → "api.example.com:8080").
fn host_of(url: &str) -> String {
    let rest = url.trim();
    let rest = rest.split_once("://").map_or(rest, |(_, r)| r);
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.to_lowercase()
}

/// True only for addresses of this very Mac; anything unclear counts as online.
fn is_this_mac(url: &str) -> bool {
    let host = host_of(url);
    let name = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(v6),
        None => host.split(':').next().unwrap_or(&host),
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

impl Settings {
    /// Whether the summary of a finished meeting may be written by itself.
    pub fn auto_summary(&self) -> AutoSummary {
        if !self.meetings.auto_summary {
            return AutoSummary::Off;
        }
        match self.ai.online_service() {
            Some(service) if self.meetings.auto_summary_consent.as_ref() != Some(&service) => {
                AutoSummary::NeedsConsent(service)
            }
            _ => AutoSummary::Allowed,
        }
    }

    /// The user's first name, if one was given.
    pub fn user_name(&self) -> Option<&str> {
        Some(self.user_name.trim()).filter(|n| !n.is_empty())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            ui_language: UiLanguage::default(),
            theme: Theme::default(),
            ui_scale: UiScale::default(),
            dictation: DictationSettings::default(),
            meetings: MeetingSettings::default(),
            ai: AiSettings::default(),
            history: HistorySettings::default(),
            updates: UpdateSettings::default(),
            onboarding_done: false,
            user_name: String::new(),
            transcription_model: TranscriptionModel::default(),
            show_in_dock: false,
            mcp: McpSettings::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_summaries_need_an_agreement_for_each_online_service() {
        // Settings saved before the question existed: on, with an online provider.
        let mut s: Settings = serde_json::from_str(
            r#"{"meetings":{"auto_summary":true},"ai":{"provider":"mistral"}}"#,
        )
        .expect("old settings");
        assert_eq!(
            s.auto_summary(),
            AutoSummary::NeedsConsent("Mistral".into())
        );
        s.meetings.auto_summary_consent = Some("Mistral".into());
        assert_eq!(s.auto_summary(), AutoSummary::Allowed);
        // Another service: asked again.
        s.ai.provider = ProviderKind::OpenAi;
        assert!(matches!(s.auto_summary(), AutoSummary::NeedsConsent(_)));
        s.meetings.auto_summary = false;
        assert_eq!(s.auto_summary(), AutoSummary::Off);
    }

    #[test]
    fn only_addresses_of_this_mac_are_local() {
        let mut s = Settings::default();
        for local in [
            "http://127.0.0.1:11434",
            "http://localhost:1234/v1",
            "LOCALHOST",
            "http://[::1]:11434/",
        ] {
            s.ai.ollama.base_url = local.into();
            assert_eq!(s.auto_summary(), AutoSummary::Allowed, "{local}");
        }
        for online in [
            "https://localhost.example.com",
            "http://127.0.0.1@example.com/v1",
            "http://192.168.1.20:11434",
            "https://example.com/localhost",
            "http://example.com\\@localhost/",
            "",
        ] {
            s.ai.ollama.base_url = online.into();
            assert!(
                matches!(s.auto_summary(), AutoSummary::NeedsConsent(_)),
                "{online}"
            );
        }
    }

    #[test]
    fn new_defaults_never_change_an_existing_installation() {
        // A file from 0.4.x without the newer keys: the user keeps what they had.
        let old: Settings = serde_json::from_str(
            r#"{"dictation":{"hotkey":{"key_code":49,"modifiers":{"option":true}},"mode":"hold_or_tap","voice_commands":true},"meetings":{"auto_summary":true}}"#,
        )
        .expect("old file");
        assert!(old.meetings.learn_my_voice);
        assert!(old.dictation.voice_commands);
        assert_eq!(old.dictation.hotkey.key_code, 49);
        assert_eq!(old.dictation.mode, HotkeyMode::HoldOrTap);
        // A new installation gets the new defaults, and they survive a save and reload.
        let new = Settings::default();
        assert!(!new.meetings.learn_my_voice);
        let again: Settings =
            serde_json::from_str(&serde_json::to_string(&new).expect("save")).expect("load");
        assert!(!again.meetings.learn_my_voice);
    }

    #[test]
    fn interface_size_steps_stay_in_range() {
        assert_eq!(UiScale::default().factor(), 1.0);
        assert_eq!(UiScale::Medium.step(true), UiScale::Large);
        assert_eq!(UiScale::ExtraLarge.step(true), UiScale::ExtraLarge);
        assert_eq!(UiScale::Small.step(false), UiScale::Small);
        assert_eq!(UiScale::Large.step(false), UiScale::Medium);
    }

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert_eq!(s.schema_version, 1);
        assert_eq!(s.ui_language, UiLanguage::System);
        assert_eq!(s.theme, Theme::System);
        let d = &s.dictation;
        assert_eq!(d.hotkey.key_code, 61);
        assert!(!d.hotkey.modifiers.option);
        assert!(!d.hotkey.modifiers.command);
        assert_eq!(d.mode, HotkeyMode::HoldOnly);
        assert!(d.sounds_enabled && d.add_space_after_paste && d.light_cleanup);
        assert!(!d.voice_commands && !d.copy_only);
        assert!(!s.meetings.learn_my_voice && s.meetings.identify_speakers);
        assert_eq!(d.sound_volume, 0.6);
        assert_eq!(d.max_duration_secs, 600);
        assert_eq!(d.dictation_languages, ["fr", "en"]);
        assert!(d.show_resting_pill);
        assert_eq!(d.pill_position, PillPosition::Center);
        assert!(!s.show_in_dock);
        assert!(!s.mcp.enabled && !s.mcp.share_dictations);
        assert!(s.meetings.auto_summary && s.meetings.open_panel);
        assert!(s.meetings.capture_system_audio);
        assert!(s.meetings.keep_audio);
        assert_eq!(s.meetings.audio_retention_days, None);
        assert_eq!(s.meetings.summary_language, SummaryLanguage::SameAsMeeting);
        assert_eq!(s.ai.provider, ProviderKind::Ollama);
        assert_eq!(s.ai.ollama.base_url, "http://127.0.0.1:11434");
        assert_eq!(s.ai.openai.keychain_account, "openai-compatible");
        assert!(s.history.enabled);
        assert_eq!(s.history.retention, Retention::Forever);
        assert!(s.updates.auto_check && !s.updates.auto_install);
        assert!(!s.onboarding_done);
    }

    #[test]
    fn json_round_trip() {
        let s = Settings {
            ui_language: UiLanguage::Fr,
            dictation: DictationSettings {
                microphone_uid: Some("abc".to_owned()),
                ..DictationSettings::default()
            },
            meetings: MeetingSettings {
                summary_prompt_id: Some(PromptId(5)),
                summary_language: SummaryLanguage::Code("de".to_owned()),
                audio_retention_days: Some(30),
                ..MeetingSettings::default()
            },
            ai: AiSettings {
                provider: ProviderKind::OpenAiCompatible,
                ..AiSettings::default()
            },
            history: HistorySettings {
                retention: Retention::Weeks2,
                ..HistorySettings::default()
            },
            ..Settings::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn missing_sections_and_unknown_fields_give_defaults() {
        let s: Settings = serde_json::from_str(
            r#"{"future_field": 1, "dictation": {"copy_only": true, "zzz": 2}}"#,
        )
        .unwrap();
        assert!(s.dictation.copy_only);
        assert!(s.dictation.sounds_enabled);
        assert_eq!(s.dictation.hotkey, Hotkey::default());
        assert_eq!(s.ai, AiSettings::default());
        let empty: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Settings::default());
    }

    #[test]
    fn each_job_uses_its_model_or_the_main_one() {
        let mut ai = AiSettings {
            provider: ProviderKind::Mistral,
            ..AiSettings::default()
        };
        ai.mistral.model = "mistral-medium-latest".into();
        ai.mistral.tasks.summary = "mistral-large-latest".into();
        // Another provider's choices do not apply.
        ai.anthropic.tasks.dictation = "claude-haiku-5-5".into();
        assert_eq!(ai.model_for(AiJob::Summary), "mistral-large-latest");
        assert_eq!(ai.model_for(AiJob::Dictation), "mistral-medium-latest");
        assert_eq!(ai.model_for(AiJob::Chat), "mistral-medium-latest");
        let summary = ai.for_job(AiJob::Summary);
        assert_eq!(summary.mistral.model, "mistral-large-latest");
        assert_eq!(ai.for_job(AiJob::Chat), ai);
        // Settings written before 0.6.2 have no per-job models.
        let old: AiSettings =
            serde_json::from_str(r#"{"provider":"mistral","mistral":{"model":"m"}}"#).unwrap();
        assert_eq!(old.mistral.tasks, TaskModels::default());
        assert!(old.share_vocabulary, "on for settings written before 0.6.3");
        assert_eq!(old.model_for(AiJob::Summary), "m");
    }

    #[test]
    fn apps_are_categorised() {
        assert_eq!(
            AppCategory::from_bundle_id("com.apple.mail"),
            AppCategory::Email
        );
        assert_eq!(
            AppCategory::from_bundle_id("com.tinyspeck.slackmacgap"),
            AppCategory::Chat
        );
        assert_eq!(
            AppCategory::from_bundle_id("com.jetbrains.intellij"),
            AppCategory::Code
        );
        assert_eq!(AppCategory::from_bundle_id("notion.id"), AppCategory::Notes);
        assert_eq!(
            AppCategory::from_bundle_id("com.apple.Safari"),
            AppCategory::Other
        );
        assert!(PressEnter::ChatApps.applies_to(AppCategory::Chat));
        assert!(!PressEnter::ChatApps.applies_to(AppCategory::Email));
        assert_eq!(
            AppStyles::default().get(AppCategory::Email),
            WritingStyle::Formal
        );
    }
}
