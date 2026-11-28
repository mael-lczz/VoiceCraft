//! Prompts: summary prompts, merge prompts and chat (ask) templates, with an editor; the chat
//! type also lists the questions offered in a meeting's Chat tab.

use cv_domain::{PromptId, Settings};
use cv_llm::DefaultPrompts;
use cv_storage::{Prompt, PromptKind};
use egui::{Align, Id, Layout, TextEdit, Ui, vec2};

use super::SettingsView;
use super::choices::{prompt_lang, starter_template, template_for_preset};
use super::prompt_option_label;
use crate::app::CraftApp;
use crate::theme::{self, CONTROL_HEIGHT, Tokens, space};
use crate::widgets::{self, ConfirmText};

pub struct PromptsState {
    kind: PromptKind,
    prompts: Vec<Prompt>,
    loaded_kind: Option<PromptKind>,
    reload: bool,
    selected: Option<PromptId>,
    /// Prompt whose text is in the editor buffers.
    edit_id: Option<PromptId>,
    name: String,
    body: String,
    confirm_delete: Option<PromptId>,
    /// Draft of the questions offered in the Chat tab (loaded when the chat type is shown).
    suggestions: Option<Vec<String>>,
    focus_suggestion: Option<usize>,
}

impl PromptsState {
    /// Shows the chat type (development snapshot tour).
    pub fn tour_show_chat(&mut self) {
        self.kind = PromptKind::Ask;
        self.reload = true;
    }
}

impl Default for PromptsState {
    fn default() -> Self {
        Self {
            kind: PromptKind::Summary,
            prompts: Vec::new(),
            loaded_kind: None,
            reload: true,
            selected: None,
            edit_id: None,
            name: String::new(),
            body: String::new(),
            confirm_delete: None,
            suggestions: None,
            focus_suggestion: None,
        }
    }
}

enum Action {
    Save,
    Restore,
    AskDelete(PromptId),
    UseFor(Option<PromptId>),
    New,
    Select(PromptId),
}

/// Prompt the settings point to, ignoring a prompt that no longer exists
/// (`None` = the default prompt).
pub fn configured_prompt(
    settings: &Settings,
    kind: PromptKind,
    prompts: &[Prompt],
) -> Option<PromptId> {
    let configured = match kind {
        PromptKind::Summary => settings.meetings.summary_prompt_id,
        PromptKind::Merge => settings.meetings.merge_prompt_id,
        PromptKind::Ask => None,
    };
    configured.filter(|id| prompts.iter().any(|p| p.id == *id && !p.is_default))
}

/// Whether the prompt is the one used for its kind.
pub fn is_in_use(settings: &Settings, kind: PromptKind, prompts: &[Prompt], p: &Prompt) -> bool {
    match configured_prompt(settings, kind, prompts) {
        Some(id) => id == p.id,
        None => p.is_default,
    }
}

/// A default or preset prompt has built-in text to go back to.
pub fn has_builtin_text(p: &Prompt) -> bool {
    p.preset_key
        .as_deref()
        .is_some_and(|k| template_for_preset(k).is_some())
}

/// Custom prompts are the only ones that can be deleted.
pub fn is_custom(p: &Prompt) -> bool {
    !p.is_default && p.preset_key.is_none()
}

impl PromptsState {
    fn load(&mut self, app: &mut CraftApp) {
        match app.shared.storage.list_prompts(self.kind) {
            Ok(list) => self.prompts = list,
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        self.loaded_kind = Some(self.kind);
        self.reload = false;
        let still_there = self
            .selected
            .is_some_and(|id| self.prompts.iter().any(|p| p.id == id));
        if !still_there {
            let in_use = self
                .prompts
                .iter()
                .find(|p| is_in_use(&app.settings, self.kind, &self.prompts, p))
                .or_else(|| self.prompts.first());
            self.selected = in_use.map(|p| p.id);
        }
    }

    /// Creates a prompt of `kind` filled with the built-in text and selects it.
    pub fn create_new(&mut self, app: &mut CraftApp, kind: PromptKind) {
        let lang = prompt_lang(app.i18n.lang());
        let body = DefaultPrompts::get(lang, starter_template(kind));
        match app
            .shared
            .storage
            .create_prompt(kind, &app.t("prompts-new-name"), body)
        {
            Ok(id) => {
                self.kind = kind;
                self.selected = Some(id);
                self.edit_id = None;
                self.reload = true;
            }
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
    }

    fn selected_prompt(&self) -> Option<Prompt> {
        let id = self.selected?;
        self.prompts.iter().find(|p| p.id == id).cloned()
    }

    fn default_id(&self) -> Option<PromptId> {
        self.prompts
            .iter()
            .find(|p| p.is_default)
            .or_else(|| self.prompts.first())
            .map(|p| p.id)
    }
}

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let st = &mut view.prompts;
    let kinds = [
        (PromptKind::Summary, "settings-prompts-summary"),
        (PromptKind::Merge, "settings-prompts-merge"),
        (PromptKind::Ask, "settings-prompts-ask"),
    ];
    let labels: Vec<String> = kinds.iter().map(|(_, key)| app.t(key)).collect();
    let current = kinds.iter().position(|(k, _)| *k == st.kind).unwrap_or(0);
    if let Some(index) = widgets::segmented(ui, t, &labels, current)
        && let Some((kind, _)) = kinds.get(index)
        && *kind != st.kind
    {
        st.kind = *kind;
        st.suggestions = None;
        st.selected = None;
        st.edit_id = None;
        st.reload = true;
    }
    if st.kind == PromptKind::Ask {
        // The suggested questions come first: they are what people change most often.
        suggestions_editor(ui, app, st, t);
        ui.add_space(space::L);
        widgets::section_header(ui, t, &app.t("settings-chat-instructions"));
        ui.label(widgets::muted(t, app.t("settings-prompts-ask-note")));
    }
    ui.add_space(space::S);
    if st.reload || st.loaded_kind != Some(st.kind) {
        st.load(app);
    }
    if let Some(prompt) = st.selected_prompt()
        && st.edit_id != Some(prompt.id)
    {
        st.edit_id = Some(prompt.id);
        st.name = prompt.name.clone();
        st.body = prompt.body.clone();
    }

    let mut action = None;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(theme::LIST_WIDTH, 0.0),
            Layout::top_down(Align::Min),
            |ui| list(ui, app, st, t, &mut action),
        );
        ui.add_space(space::M);
        let width = ui.available_width().max(0.0);
        ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            editor(ui, app, st, t, &mut action);
        });
    });

    if let Some(action) = action {
        apply(app, st, action);
    }
    confirm_delete(ui, app, st, t);
}

/// The questions offered in an empty Chat tab: edit, remove, add, restore the built-in ones.
/// Changes are saved once no question field has the keyboard focus.
fn suggestions_editor(ui: &mut Ui, app: &mut CraftApp, st: &mut PromptsState, t: &Tokens) {
    use crate::views::meetings::chat_suggestions;
    widgets::section_header(ui, t, &app.t("settings-chat-suggestions"));
    ui.label(widgets::muted(t, app.t("settings-chat-suggestions-note")));
    ui.add_space(space::S);
    let current = chat_suggestions(app);
    let draft = st.suggestions.get_or_insert_with(|| current.clone());
    let mut remove = None;
    let mut focused = false;
    for (index, question) in draft.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let remove_label = app.t("settings-chat-suggestion-remove");
            let field = ui.add(
                TextEdit::singleline(question)
                    .id(Id::unique(("chat-suggestion", index)))
                    .hint_text(app.t("settings-chat-suggestion-hint"))
                    .desired_width((ui.available_width() - 120.0).max(160.0))
                    .min_size(vec2(0.0, CONTROL_HEIGHT)),
            );
            if st.focus_suggestion == Some(index) {
                field.request_focus();
                st.focus_suggestion = None;
            }
            focused |= field.has_focus();
            if ui
                .add(widgets::ghost_button(t, &remove_label).small())
                .clicked()
            {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove {
        draft.remove(index);
    }
    ui.add_space(space::XS);
    let mut restore = false;
    ui.horizontal_wrapped(|ui| {
        if draft.len() < cv_domain::settings::MAX_CHAT_SUGGESTIONS
            && ui
                .add(
                    widgets::secondary_button(t, &app.t("settings-chat-suggestion-add"))
                        .icon(crate::icons::Icon::Plus)
                        .small(),
                )
                .clicked()
        {
            draft.push(String::new());
            st.focus_suggestion = Some(draft.len() - 1);
        }
        if app.settings.meetings.chat_suggestions.is_some()
            && ui
                .add(widgets::ghost_button(t, &app.t("settings-chat-suggestions-restore")).small())
                .clicked()
        {
            restore = true;
        }
    });
    if restore {
        app.edit_settings(|s| s.meetings.chat_suggestions = None);
        st.suggestions = None;
        return;
    }
    let cleaned: Vec<String> = draft
        .iter()
        .map(|q| q.trim().to_owned())
        .filter(|q| !q.is_empty())
        .collect();
    if !focused && st.focus_suggestion.is_none() && cleaned != current {
        app.edit_settings(|s| s.meetings.chat_suggestions = Some(cleaned));
    }
}

fn list(ui: &mut Ui, app: &CraftApp, st: &PromptsState, t: &Tokens, action: &mut Option<Action>) {
    for prompt in &st.prompts {
        let mut label = prompt_option_label(app, prompt);
        if is_in_use(&app.settings, st.kind, &st.prompts, prompt) && st.kind != PromptKind::Ask {
            label = app.t_args("prompts-in-use-label", &[("name", label.into())]);
        }
        if widgets::nav_item(ui, t, &label, None, st.selected == Some(prompt.id)).clicked() {
            *action = Some(Action::Select(prompt.id));
        }
    }
    ui.add_space(space::S);
    if ui
        .add(widgets::secondary_button(t, &app.t("prompts-new")).icon(crate::icons::Icon::Plus))
        .clicked()
    {
        *action = Some(Action::New);
    }
}

fn editor(
    ui: &mut Ui,
    app: &CraftApp,
    st: &mut PromptsState,
    t: &Tokens,
    action: &mut Option<Action>,
) {
    let Some(prompt) = st.selected_prompt() else {
        ui.label(widgets::muted(t, app.t("prompts-empty")));
        return;
    };
    let name_label = ui.label(app.t("prompts-name"));
    ui.add(
        TextEdit::singleline(&mut st.name)
            .id(Id::unique(("prompt-name", prompt.id.0)))
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, CONTROL_HEIGHT)),
    )
    .labelled_by(name_label.id);
    ui.add_space(space::S);
    let body_label = ui.label(app.t("prompts-body"));
    ui.add(
        TextEdit::multiline(&mut st.body)
            .id(Id::unique(("prompt-body", prompt.id.0)))
            .desired_width(f32::INFINITY)
            .desired_rows(14),
    )
    .labelled_by(body_label.id);
    ui.add_space(space::S);

    let radio_key = match st.kind {
        PromptKind::Summary => Some("prompts-use-summaries"),
        PromptKind::Merge => Some("prompts-use-merges"),
        PromptKind::Ask => None,
    };
    if let Some(key) = radio_key {
        let in_use = is_in_use(&app.settings, st.kind, &st.prompts, &prompt);
        if widgets::radio(ui, t, in_use, &app.t(key)).clicked() && !in_use {
            let value = if prompt.is_default {
                None
            } else {
                Some(prompt.id)
            };
            *action = Some(Action::UseFor(value));
        }
    }

    let dirty = st.name != prompt.name || st.body != prompt.body;
    let valid = !st.name.trim().is_empty() && !st.body.trim().is_empty();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                dirty && valid,
                widgets::primary_button(t, &app.t("common-save")),
            )
            .clicked()
        {
            *action = Some(Action::Save);
        }
        if ui
            .add(widgets::secondary_button(
                t,
                &app.t("prompts-restore-default"),
            ))
            .clicked()
        {
            *action = Some(Action::Restore);
        }
        if is_custom(&prompt)
            && ui
                .add(
                    widgets::danger_button(t, &app.t("common-delete"))
                        .icon(crate::icons::Icon::Trash),
                )
                .clicked()
        {
            *action = Some(Action::AskDelete(prompt.id));
        }
    });
    let hint = if has_builtin_text(&prompt) {
        app.t("prompts-restore-hint-builtin")
    } else {
        app.t("prompts-restore-hint-custom")
    };
    ui.add(egui::Label::new(widgets::small_muted(t, hint)).wrap());
}

fn apply(app: &mut CraftApp, st: &mut PromptsState, action: Action) {
    let storage = app.shared.storage.clone();
    let failed = |app: &mut CraftApp| app.notice = Some(app.t("common-error-generic"));
    match action {
        Action::Select(id) => st.selected = Some(id),
        Action::New => st.create_new(app, st.kind),
        Action::Save => {
            if let Some(id) = st.selected {
                match storage.update_prompt(id, st.name.trim(), &st.body) {
                    Ok(()) => st.reload = true,
                    Err(_) => failed(app),
                }
            }
        }
        Action::Restore => {
            let Some(prompt) = st.selected_prompt() else {
                return;
            };
            let template = prompt.preset_key.as_deref().and_then(template_for_preset);
            match template {
                Some(template) => {
                    let text = DefaultPrompts::get(prompt_lang(app.i18n.lang()), template);
                    match storage.reset_prompt_body(prompt.id, text) {
                        Ok(()) => {
                            st.reload = true;
                            st.edit_id = None;
                        }
                        Err(_) => failed(app),
                    }
                }
                // A custom prompt has no built-in text: go back to the default prompt.
                None => {
                    st.selected = st.default_id();
                    st.edit_id = None;
                }
            }
        }
        Action::AskDelete(id) => st.confirm_delete = Some(id),
        Action::UseFor(value) => {
            let kind = st.kind;
            app.edit_settings(|s| match kind {
                PromptKind::Summary => s.meetings.summary_prompt_id = value,
                PromptKind::Merge => s.meetings.merge_prompt_id = value,
                PromptKind::Ask => {}
            });
        }
    }
}

fn confirm_delete(ui: &Ui, app: &mut CraftApp, st: &mut PromptsState, t: &Tokens) {
    let Some(id) = st.confirm_delete else { return };
    let name = st
        .prompts
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let title = app.t_args("prompts-confirm-delete-title", &[("name", name.into())]);
    let text = ConfirmText {
        title: &title,
        body: &app.t("prompts-confirm-delete-body"),
        confirm: &app.t("common-delete"),
        cancel: &app.t("common-cancel"),
    };
    let Some(confirmed) = widgets::confirm_modal(ui.ctx(), t, Id::unique("prompt-delete"), &text)
    else {
        return;
    };
    st.confirm_delete = None;
    if !confirmed {
        return;
    }
    match app.shared.storage.delete_prompt(id) {
        Ok(()) => {
            // Settings must not keep pointing to a deleted prompt.
            app.edit_settings(|s| {
                if s.meetings.summary_prompt_id == Some(id) {
                    s.meetings.summary_prompt_id = None;
                }
                if s.meetings.merge_prompt_id == Some(id) {
                    s.meetings.merge_prompt_id = None;
                }
            });
            st.selected = None;
            st.edit_id = None;
            st.reload = true;
        }
        Err(_) => app.notice = Some(app.t("common-error-generic")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(id: i64, is_default: bool, preset: Option<&str>) -> Prompt {
        Prompt {
            id: PromptId(id),
            kind: PromptKind::Summary,
            name: format!("p{id}"),
            body: String::new(),
            preset_key: preset.map(str::to_owned),
            is_default,
            created_at_ms: 0,
            updated_at_ms: 0,
        }
    }

    fn list() -> Vec<Prompt> {
        vec![
            prompt(1, true, Some("summary-default")),
            prompt(2, false, Some("summary-interview")),
            prompt(3, false, None),
        ]
    }

    #[test]
    fn default_is_in_use_without_setting() {
        let prompts = list();
        let s = Settings::default();
        assert!(is_in_use(&s, PromptKind::Summary, &prompts, &prompts[0]));
        assert!(!is_in_use(&s, PromptKind::Summary, &prompts, &prompts[1]));
    }

    #[test]
    fn configured_prompt_is_in_use() {
        let prompts = list();
        let mut s = Settings::default();
        s.meetings.summary_prompt_id = Some(PromptId(2));
        assert!(is_in_use(&s, PromptKind::Summary, &prompts, &prompts[1]));
        assert!(!is_in_use(&s, PromptKind::Summary, &prompts, &prompts[0]));
        // Merge uses its own setting.
        assert!(is_in_use(&s, PromptKind::Merge, &prompts, &prompts[0]));
    }

    #[test]
    fn deleted_prompt_falls_back_to_default() {
        let prompts = list();
        let mut s = Settings::default();
        s.meetings.merge_prompt_id = Some(PromptId(99));
        assert_eq!(configured_prompt(&s, PromptKind::Merge, &prompts), None);
        assert!(is_in_use(&s, PromptKind::Merge, &prompts, &prompts[0]));
    }

    #[test]
    fn builtin_text_and_custom() {
        let prompts = list();
        assert!(has_builtin_text(&prompts[0]));
        assert!(has_builtin_text(&prompts[1]));
        assert!(!has_builtin_text(&prompts[2]));
        assert!(!is_custom(&prompts[0]));
        assert!(!is_custom(&prompts[1]));
        assert!(is_custom(&prompts[2]));
    }
}
