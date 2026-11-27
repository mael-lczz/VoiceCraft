//! cv-domain: shared types, ids, settings and the `Activity` counters.
#![forbid(unsafe_code)]

pub mod activity;
pub mod app;
pub mod ids;
pub mod settings;

pub use activity::{Activity, ActivityGuard, ActivityKind, ActivitySnapshot};
pub use ids::{HistoryId, MeetingId, PromptId, SegmentId, VocabId};
pub use settings::{
    AiSettings, DictationSettings, HistorySettings, Hotkey, HotkeyMode, InputSensitivity,
    MeetingSettings, Modifiers, OllamaSettings, OpenAiSettings, ProviderKind, Retention,
    SETTINGS_SCHEMA_VERSION, Settings, SummaryLanguage, Theme, UiLanguage, UpdateSettings,
};
