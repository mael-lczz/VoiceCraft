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
    /// Option+Space.
    fn default() -> Self {
        Self {
            key_code: 49,
            modifiers: Modifiers {
                option: true,
                ..Modifiers::default()
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyMode {
    #[default]
    HoldOrTap,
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
            voice_commands: true,
            max_duration_secs: 600,
            dictation_languages: vec!["fr".to_owned(), "en".to_owned()],
            show_resting_pill: true,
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
}

impl Default for MeetingSettings {
    fn default() -> Self {
        Self {
            capture_system_audio: true,
            summary_prompt_id: None,
            summary_language: SummaryLanguage::default(),
            merge_prompt_id: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    Ollama,
    OpenAiCompatible,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OllamaSettings {
    pub base_url: String,
    pub model: String,
}

impl Default for OllamaSettings {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:11434".to_owned(),
            model: String::new(),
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
}

impl Default for OpenAiSettings {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            model: String::new(),
            keychain_account: "openai-compatible".to_owned(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub provider: ProviderKind,
    pub ollama: OllamaSettings,
    pub openai: OpenAiSettings,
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
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            retention: Retention::default(),
        }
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
    pub dictation: DictationSettings,
    pub meetings: MeetingSettings,
    pub ai: AiSettings,
    pub history: HistorySettings,
    pub updates: UpdateSettings,
    pub onboarding_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            ui_language: UiLanguage::default(),
            theme: Theme::default(),
            dictation: DictationSettings::default(),
            meetings: MeetingSettings::default(),
            ai: AiSettings::default(),
            history: HistorySettings::default(),
            updates: UpdateSettings::default(),
            onboarding_done: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert_eq!(s.schema_version, 1);
        assert_eq!(s.ui_language, UiLanguage::System);
        assert_eq!(s.theme, Theme::System);
        let d = &s.dictation;
        assert_eq!(d.hotkey.key_code, 49);
        assert!(d.hotkey.modifiers.option);
        assert!(!d.hotkey.modifiers.command);
        assert_eq!(d.mode, HotkeyMode::HoldOrTap);
        assert!(d.sounds_enabled && d.add_space_after_paste && d.light_cleanup);
        assert!(d.voice_commands && !d.copy_only);
        assert_eq!(d.sound_volume, 0.6);
        assert_eq!(d.max_duration_secs, 600);
        assert_eq!(d.dictation_languages, ["fr", "en"]);
        assert!(d.show_resting_pill);
        assert!(s.meetings.capture_system_audio);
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
}
