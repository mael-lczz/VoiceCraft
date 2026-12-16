//! cv-domain: shared types, ids, settings and the `Activity` counters.
#![forbid(unsafe_code)]

pub mod activity;
pub mod app;
pub mod ids;
pub mod settings;

pub use activity::{Activity, ActivityGuard, ActivityKind, ActivitySnapshot};
pub use ids::{FolderId, HistoryId, MarkId, MeetingId, PromptId, SegmentId, VocabId};
pub use settings::{
    AiJob, AiSettings, AppCategory, AppStyles, AutoSummary, DeletedStats, DictationSettings,
    HistorySettings, Hotkey, HotkeyMode, InputSensitivity, MeetingSettings, Modifiers,
    OllamaSettings, OpenAiSettings, PressEnter, ProviderKind, Retention, SETTINGS_SCHEMA_VERSION,
    Settings, SummaryLanguage, TaskModels, Theme, TranscriptionModel, UiLanguage, UiScale,
    UpdateSettings, WritingStyle,
};
