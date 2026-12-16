//! Settings: General, Dictation, Transcription, Meetings, AI and MCP, Prompts, My data,
//! Permissions.

mod ai;
mod audio;
mod backup;
mod choices;
mod data;
mod diagnostic;
mod dictation;
mod export;
mod general;
mod history;
mod licences;
mod mcp;
mod meetings;
mod permissions;
mod prompts;
mod transcription;

use std::collections::HashMap;

use cv_domain::Settings;
use cv_domain::app::{Command, ShortcutCapture};
use cv_domain::settings::Hotkey;
use cv_storage::{Prompt, PromptKind};
use egui::{Response, ScrollArea, TextEdit, Ui};

use self::licences::NoticeLine;
use self::prompts::PromptsState;
use crate::app::CraftApp;
use crate::theme::{self, space};
use crate::widgets;

/// Public link shown in About. Empty until the project has a public page.
pub const ABOUT_PUBLIC_URL: &str = "";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Dictation,
    Transcription,
    Meetings,
    /// AI provider, models, AI features, and the MCP access of AI apps.
    Ai,
    Prompts,
    Data,
    Permissions,
}

impl SettingsTab {
    const ALL: [Self; 8] = [
        Self::General,
        Self::Dictation,
        Self::Transcription,
        Self::Meetings,
        Self::Ai,
        Self::Prompts,
        Self::Data,
        Self::Permissions,
    ];

    fn label_key(self) -> &'static str {
        match self {
            Self::General => "settings-tab-general",
            Self::Dictation => "settings-tab-dictation",
            Self::Transcription => "settings-tab-transcription",
            Self::Meetings => "settings-tab-meetings",
            Self::Prompts => "settings-tab-prompts",
            Self::Data => "settings-tab-data",
            Self::Permissions => "settings-tab-permissions",
            Self::Ai => "settings-tab-ai",
        }
    }
}

#[derive(Default)]
pub struct SettingsView {
    tab: SettingsTab,
    /// Text fields that save when they lose focus, by field name.
    buffers: HashMap<&'static str, String>,
    /// Microphones, listed when the Dictation tab opens.
    devices: Option<Vec<cv_audio::capture::InputDevice>>,
    /// Slider / number edits that are not committed yet.
    volume_edit: Option<f32>,
    minutes_edit: Option<u32>,
    /// Last captured shortcut that was saved (avoids saving it again while the services reset).
    last_saved_shortcut: Option<Hotkey>,
    /// "Shortcut saved" line shown under the shortcut row.
    shortcut_saved: bool,
    /// API key being typed (never stored in settings).
    api_key: String,
    /// (provider, key present) the model list was last requested for.
    models_requested: Option<(cv_domain::settings::ProviderKind, bool)>,
    /// Model rows whose model is typed by hand ("Other model…").
    manual_model: Vec<(cv_domain::settings::ProviderKind, ai::Slot)>,
    confirm_delete_history: bool,
    confirm_reset_stats: bool,
    /// Meeting audio shown in My data (cached scan) and the deletion awaiting confirmation.
    audio: crate::views::meetings::audio::AudioCache,
    confirm_audio: Option<audio::Confirm>,
    licences: Option<Vec<NoticeLine>>,
    prompts: PromptsState,
    pending_new_prompt: Option<PromptKind>,
}

impl SettingsView {
    /// Opens the Prompts tab on a new prompt of `kind` (used by the merge dialog).
    pub fn request_new_prompt(&mut self, kind: PromptKind) {
        self.pending_new_prompt = Some(kind);
        self.tab = SettingsTab::Prompts;
    }
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.settings_view);
    view.ui(ui, app);
    app.settings_view = view;
}

impl SettingsView {
    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        widgets::page_title(ui, &t, &app.t("title-settings"));
        ui.add_space(space::XS);
        let labels: Vec<String> = SettingsTab::ALL
            .iter()
            .map(|tab| app.t(tab.label_key()))
            .collect();
        let current = SettingsTab::ALL
            .iter()
            .position(|tab| *tab == self.tab)
            .unwrap_or(0);
        if let Some(index) = widgets::segmented(ui, &t, &labels, current)
            && let Some(tab) = SettingsTab::ALL.get(index)
        {
            self.tab = *tab;
        }
        if self.tab != SettingsTab::Dictation {
            self.devices = None;
            self.shortcut_saved = false;
            // Leaving the tab stops listening for a shortcut.
            if app.state.shortcut_capture == ShortcutCapture::Listening {
                app.send(Command::CancelShortcutCapture);
            }
        }
        ui.add_space(space::S);
        if let Some(kind) = self.pending_new_prompt.take() {
            self.prompts.create_new(app, kind);
        }
        ScrollArea::vertical()
            .id_salt(("settings-scroll", self.tab as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                match self.tab {
                    SettingsTab::General => general::show(ui, app, self, &t),
                    SettingsTab::Dictation => dictation::show(ui, app, self, &t),
                    SettingsTab::Transcription => transcription::show(ui, app, &t),
                    SettingsTab::Meetings => meetings::show(ui, app, &t),
                    SettingsTab::Ai => ai::show(ui, app, self, &t),
                    SettingsTab::Prompts => prompts::show(ui, app, self, &t),
                    SettingsTab::Data => data::show(ui, app, self, &t),
                    SettingsTab::Permissions => permissions::show(ui, app, &t),
                }
                ui.add_space(space::L);
            });
    }
}

/// Display name of a prompt in dropdowns: its name, marked when it is the default one.
pub fn prompt_option_label(app: &CraftApp, prompt: &Prompt) -> String {
    if prompt.is_default {
        app.t_args(
            "prompts-default-label",
            &[("name", prompt.name.clone().into())],
        )
    } else {
        prompt.name.clone()
    }
}

/// Pill switch bound to a boolean setting.
fn toggle(
    ui: &mut Ui,
    app: &mut CraftApp,
    label: &str,
    get: impl Fn(&Settings) -> bool,
    set: impl FnOnce(&mut Settings, bool),
) {
    let t = theme::tokens(ui.ctx());
    let mut value = get(&app.settings);
    if widgets::switch(ui, &t, &mut value, label).changed() {
        app.edit_settings(|s| set(s, value));
    }
    ui.add_space(space::XS);
}

/// Width taken by a switch, to indent the hint under it.
const SWITCH_INDENT: f32 = theme::TOGGLE_SIZE.0 + space::M - 2.0;

/// One-line hint under a switch, aligned with its label.
fn switch_hint(ui: &mut Ui, text: &str) {
    let t = theme::tokens(ui.ctx());
    ui.horizontal(|ui| {
        ui.add_space(SWITCH_INDENT);
        ui.add(egui::Label::new(widgets::small_muted(&t, text)).wrap());
    });
    ui.add_space(space::XS);
}

/// Single-line field kept in `buffers`; returns the new text when the user finished editing.
fn text_field(
    ui: &mut Ui,
    buffers: &mut HashMap<&'static str, String>,
    key: &'static str,
    current: &str,
    hint: &str,
) -> (Response, Option<String>) {
    let buffer = buffers.entry(key).or_insert_with(|| current.to_owned());
    // The width comes from the form row (`spacing.text_edit_width`).
    let response = ui.add(TextEdit::singleline(buffer).hint_text(hint));
    let mut committed = None;
    if response.lost_focus() && buffer.as_str() != current {
        committed = Some(buffer.clone());
    } else if !response.has_focus() && buffer.as_str() != current {
        *buffer = current.to_owned();
    }
    (response, committed)
}

impl SettingsView {
    /// Shows the chat prompts and suggested questions (development snapshot tour).
    pub fn tour_show_chat(&mut self) {
        self.prompts.tour_show_chat();
    }

    /// Opens a given tab (used by the development snapshot tour).
    pub fn set_tab(&mut self, tab: SettingsTab) {
        self.tab = tab;
    }
}
