//! Vocabulary: phrase to replacement pairs.

use cv_domain::VocabId;
use cv_storage::{MAX_VOCABULARY, StorageError, VocabEntry};
use egui::{Align, Id, Key, Layout, RichText, ScrollArea, TextEdit, Ui};

use crate::app::CraftApp;
use crate::format::num;
use crate::theme::{self, CONTROL_HEIGHT, Tokens, space};
use crate::widgets::{self, ConfirmText};

/// User-facing category of a storage error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VocabError {
    Full,
    Empty,
    Duplicate,
    Other,
}

fn classify(error: &StorageError) -> VocabError {
    match error {
        StorageError::VocabularyFull => VocabError::Full,
        StorageError::EmptyPhrase => VocabError::Empty,
        StorageError::DuplicatePhrase => VocabError::Duplicate,
        _ => VocabError::Other,
    }
}

fn error_message(app: &CraftApp, error: VocabError) -> String {
    match error {
        VocabError::Full => app.t_args("vocab-error-full", &[("max", num(MAX_VOCABULARY as u64))]),
        VocabError::Empty => app.t("vocab-error-empty"),
        VocabError::Duplicate => app.t("vocab-error-duplicate"),
        VocabError::Other => app.t("common-error-generic"),
    }
}

/// Room taken by the arrow between the two fields.
const ARROW_WIDTH: f32 = 4.0;

#[derive(Default)]
pub struct VocabView {
    entries: Vec<VocabEntry>,
    loaded_version: Option<u64>,
    loaded: bool,
    new_phrase: String,
    new_replacement: String,
    editing: Option<(VocabId, String, String)>,
    confirm_delete: Option<(VocabId, String)>,
    error: Option<VocabError>,
    focus_phrase: bool,
}

enum Action {
    Add,
    SaveEdit,
    Delete(VocabId, String),
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.vocab);
    view.ui(ui, app);
    app.vocab = view;
}

impl VocabView {
    fn reload(&mut self, app: &mut CraftApp) {
        match app.shared.storage.list_vocab() {
            Ok(rows) => self.entries = rows,
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        self.loaded = true;
        self.loaded_version = Some(app.state.data_version);
    }

    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        if !self.loaded || self.loaded_version != Some(app.state.data_version) {
            self.reload(app);
        }
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            widgets::page_title(ui, &t, &app.t("title-vocabulary"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(widgets::muted(
                    &t,
                    app.t_args(
                        "vocab-counter",
                        &[
                            ("count", num(self.entries.len() as u64)),
                            ("max", num(MAX_VOCABULARY as u64)),
                        ],
                    ),
                ));
            });
        });
        ui.label(widgets::muted(&t, app.t("vocab-intro")));

        let mut action = self.add_row(ui, app, &t);
        // Fixed-height error line so nothing moves when an error appears.
        ui.horizontal(|ui| {
            ui.set_min_height(space::XL);
            if let Some(error) = self.error {
                ui.label(widgets::error_text(&t, error_message(app, error)));
            }
        });

        ScrollArea::vertical()
            .id_salt("vocab-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.entries.is_empty() {
                    widgets::empty_state(ui, &t, &app.t("vocab-empty"), None);
                }
                for entry in &self.entries {
                    if let Some(a) = row(ui, app, &t, entry, &mut self.editing) {
                        action = Some(a);
                    }
                }
                ui.add_space(space::L);
            });

        match action {
            Some(Action::Add) => self.add(app),
            Some(Action::SaveEdit) => self.save_edit(app),
            Some(Action::Delete(id, phrase)) => self.confirm_delete = Some((id, phrase)),
            None => {}
        }
        self.confirmation(ui, app, &t);
    }

    fn add_row(&mut self, ui: &mut Ui, app: &CraftApp, t: &Tokens) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let add = ui.add(
                    widgets::primary_button(t, &app.t("vocab-add")).icon(crate::icons::Icon::Plus),
                );
                let field_width =
                    ((ui.available_width() - ARROW_WIDTH - 3.0 * space::S) / 2.0).max(0.0);
                let replacement = ui.add(
                    TextEdit::singleline(&mut self.new_replacement)
                        .hint_text(app.t("vocab-replacement-hint"))
                        .desired_width(field_width)
                        .align(egui::Align2::LEFT_CENTER)
                        .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                );
                ui.label(widgets::muted(t, "→"));
                let phrase = ui.add(
                    TextEdit::singleline(&mut self.new_phrase)
                        .id(Id::unique("vocab-new-phrase"))
                        .hint_text(app.t("vocab-phrase-hint"))
                        .desired_width(field_width)
                        .align(egui::Align2::LEFT_CENTER)
                        .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                );
                if self.focus_phrase {
                    phrase.request_focus();
                    self.focus_phrase = false;
                }
                let enter = (replacement.lost_focus() || phrase.lost_focus())
                    && ui.input(|i| i.key_pressed(Key::Enter));
                if add.clicked() || enter {
                    action = Some(Action::Add);
                }
            });
        });
        action
    }

    fn add(&mut self, app: &mut CraftApp) {
        match app
            .shared
            .storage
            .add_vocab(&self.new_phrase, &self.new_replacement)
        {
            Ok(_) => {
                self.new_phrase.clear();
                self.new_replacement.clear();
                self.error = None;
                self.loaded = false;
                self.focus_phrase = true;
            }
            Err(e) => self.error = Some(classify(&e)),
        }
    }

    fn save_edit(&mut self, app: &mut CraftApp) {
        let Some((id, phrase, replacement)) = self.editing.clone() else {
            return;
        };
        match app.shared.storage.update_vocab(id, &phrase, &replacement) {
            Ok(()) => {
                self.editing = None;
                self.error = None;
                self.loaded = false;
            }
            Err(e) => self.error = Some(classify(&e)),
        }
    }

    fn confirmation(&mut self, ui: &Ui, app: &mut CraftApp, t: &Tokens) {
        let Some((id, phrase)) = self.confirm_delete.clone() else {
            return;
        };
        let title = app.t_args("vocab-confirm-delete-title", &[("phrase", phrase.into())]);
        let text = ConfirmText {
            title: &title,
            body: &app.t("vocab-confirm-delete-body"),
            confirm: &app.t("common-delete"),
            cancel: &app.t("common-cancel"),
        };
        let Some(confirmed) =
            widgets::confirm_modal(ui.ctx(), t, Id::unique("vocab-confirm"), &text)
        else {
            return;
        };
        self.confirm_delete = None;
        if confirmed {
            match app.shared.storage.delete_vocab(&[id]) {
                Ok(_) => {
                    self.error = None;
                    self.loaded = false;
                }
                Err(_) => app.notice = Some(app.t("common-error-generic")),
            }
        }
    }
}

fn row(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    entry: &VocabEntry,
    editing: &mut Option<(VocabId, String, String)>,
) -> Option<Action> {
    let mut action = None;
    let is_editing = editing.as_ref().is_some_and(|(id, ..)| *id == entry.id);
    ui.push_id(entry.id.0, |ui| {
        widgets::row_frame(t, false)
            .inner_margin(egui::Margin::symmetric(space::L as i8, space::S as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(CONTROL_HEIGHT);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if is_editing {
                            action = edit_controls(ui, app, t, editing);
                        } else {
                            if ui
                                .add(
                                    widgets::danger_button(t, &app.t("common-delete"))
                                        .icon(crate::icons::Icon::Trash)
                                        .small(),
                                )
                                .clicked()
                            {
                                action = Some(Action::Delete(entry.id, entry.phrase.clone()));
                            }
                            if ui
                                .add(widgets::secondary_button(t, &app.t("common-edit")).small())
                                .clicked()
                            {
                                *editing = Some((
                                    entry.id,
                                    entry.phrase.clone(),
                                    entry.replacement.clone(),
                                ));
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&entry.phrase).family(theme::semibold()),
                                    )
                                    .truncate(),
                                );
                                ui.label(widgets::muted(t, "→"));
                                ui.add(
                                    egui::Label::new(widgets::muted(t, &entry.replacement))
                                        .truncate(),
                                );
                            });
                        }
                    });
                });
            });
    });
    ui.add_space(space::S);
    action
}

fn edit_controls(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    editing: &mut Option<(VocabId, String, String)>,
) -> Option<Action> {
    let mut action = None;
    let mut cancel = false;
    if let Some((_, phrase, replacement)) = editing.as_mut() {
        if ui
            .add(widgets::secondary_button(t, &app.t("common-cancel")).small())
            .clicked()
        {
            cancel = true;
        }
        if ui
            .add(widgets::primary_button(t, &app.t("common-save")).small())
            .clicked()
        {
            action = Some(Action::SaveEdit);
        }
        let width = ((ui.available_width() - ARROW_WIDTH - 3.0 * space::S) / 2.0).max(0.0);
        ui.add(
            TextEdit::singleline(replacement)
                .desired_width(width)
                .align(egui::Align2::LEFT_CENTER)
                .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
        );
        ui.label(widgets::muted(t, "→"));
        ui.add(
            TextEdit::singleline(phrase)
                .desired_width(width)
                .align(egui::Align2::LEFT_CENTER)
                .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
        );
    }
    if cancel {
        *editing = None;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_errors_map_to_messages() {
        assert_eq!(classify(&StorageError::VocabularyFull), VocabError::Full);
        assert_eq!(classify(&StorageError::EmptyPhrase), VocabError::Empty);
        assert_eq!(
            classify(&StorageError::DuplicatePhrase),
            VocabError::Duplicate
        );
        assert_eq!(classify(&StorageError::Poisoned), VocabError::Other);
    }
}
