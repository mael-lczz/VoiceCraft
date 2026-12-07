//! History: search, multi-select, copy, inline edit, deletion with confirmation.

use std::collections::HashSet;

use cv_domain::HistoryId;
use cv_storage::HistoryEntry;
use egui::{Align, Button, Id, Key, Layout, RichText, ScrollArea, Sense};
use egui::{TextEdit, Ui};

use crate::app::CraftApp;
use crate::format::{format_local, num};
use crate::selection::{MultiSelect, fetch_limit, split_page};
use crate::theme::{self, CONTROL_HEIGHT, Tokens, space};
use crate::widgets;

/// Rows per page.
pub const PAGE_SIZE: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Confirm {
    Selected,
    All,
}

#[derive(Default)]
struct RowState {
    select: MultiSelect<HistoryId>,
    editing: Option<(HistoryId, String)>,
    show_raw: HashSet<HistoryId>,
}

enum RowAction {
    SaveEdit(HistoryId, String),
}

pub struct HistoryView {
    query: String,
    applied_query: String,
    pages: usize,
    entries: Vec<HistoryEntry>,
    has_more: bool,
    loaded_version: Option<u64>,
    reload: bool,
    rows: RowState,
    confirm: Option<Confirm>,
    /// Set by ⌘F to focus the search box on the next frame.
    pub focus_search: bool,
}

impl Default for HistoryView {
    fn default() -> Self {
        Self {
            query: String::new(),
            applied_query: String::new(),
            pages: 1,
            entries: Vec::new(),
            has_more: false,
            loaded_version: None,
            reload: true,
            rows: RowState::default(),
            confirm: None,
            focus_search: false,
        }
    }
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.history);
    view.ui(ui, app);
    app.history = view;
}

impl HistoryView {
    /// Selects the first `count` rows (development snapshot tour).
    /// Selects rows and asks to delete them (development snapshot tour).
    pub fn tour_confirm_delete(&mut self, count: usize) {
        self.tour_select(count);
        self.confirm = Some(Confirm::Selected);
    }

    pub fn tour_select(&mut self, count: usize) {
        let ids = self.ids();
        self.rows.select.clear();
        for index in 0..count.min(ids.len()) {
            self.rows.select.toggle(&ids, index);
        }
    }

    /// Reloads the list on the next frame (after the data changed outside this view).
    pub fn request_reload(&mut self) {
        self.reload = true;
    }

    fn load(&mut self, app: &mut CraftApp) {
        if self.query != self.applied_query {
            self.pages = 1;
        }
        let limit = fetch_limit(self.pages, PAGE_SIZE);
        match app.shared.storage.list_history(Some(&self.query), limit, 0) {
            Ok(mut rows) => {
                self.has_more = split_page(&mut rows, self.pages, PAGE_SIZE);
                self.entries = rows;
                let ids = self.ids();
                self.rows.select.retain_existing(&ids);
                if let Some((id, _)) = &self.rows.editing
                    && !ids.contains(id)
                {
                    self.rows.editing = None;
                }
            }
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        self.applied_query = self.query.clone();
        self.loaded_version = Some(app.state.data_version);
        self.reload = false;
    }

    fn ids(&self) -> Vec<HistoryId> {
        self.entries.iter().map(|e| e.id).collect()
    }

    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        if self.reload
            || self.loaded_version != Some(app.state.data_version)
            || self.query != self.applied_query
        {
            self.load(app);
        }
        self.delete_key(ui);

        self.header(ui, app, &t);
        self.search_box(ui, app);
        self.selection_bar(ui, app, &t);

        let mut action = None;
        ScrollArea::vertical()
            .id_salt("history-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.entries.is_empty() {
                    let title = if self.applied_query.is_empty() {
                        app.t("history-empty")
                    } else {
                        app.t("history-empty-search")
                    };
                    widgets::empty_state(ui, &t, &title, None);
                }
                let ids = self.ids();
                for (index, entry) in self.entries.iter().enumerate() {
                    if let Some(a) = draw_row(ui, app, &t, &ids, index, entry, &mut self.rows) {
                        action = Some(a);
                    }
                }
                if self.has_more {
                    ui.add_space(space::S);
                    if ui
                        .add(widgets::secondary_button(&t, &app.t("history-load-more")))
                        .clicked()
                    {
                        self.pages += 1;
                        self.reload = true;
                    }
                }
                ui.add_space(if self.rows.select.is_empty() {
                    space::L
                } else {
                    space::XXL * 2.0
                });
            });
        self.floating_selection(ui, app, &t);

        if let Some(RowAction::SaveEdit(id, text)) = action {
            match app.shared.storage.update_history_text(id, &text) {
                Ok(()) => {
                    self.rows.editing = None;
                    self.reload = true;
                }
                Err(_) => app.notice = Some(app.t("common-error-generic")),
            }
        }
        self.confirmation(ui, app, &t);
    }

    /// Delete / Backspace asks to delete the selection (not while typing).
    fn delete_key(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        if self.confirm.is_none()
            && !self.rows.select.is_empty()
            && !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            self.confirm = Some(Confirm::Selected);
        }
    }

    fn header(&mut self, ui: &mut Ui, app: &CraftApp, t: &Tokens) {
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            widgets::page_title(ui, t, &app.t("title-history"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can_delete = !self.entries.is_empty() || !self.applied_query.is_empty();
                if ui
                    .add_enabled(
                        can_delete,
                        widgets::danger_button(t, &app.t("history-delete-all"))
                            .icon(crate::icons::Icon::Trash)
                            .small(),
                    )
                    .clicked()
                {
                    self.confirm = Some(Confirm::All);
                }
            });
        });
    }

    fn search_box(&mut self, ui: &mut Ui, app: &CraftApp) {
        let response = ui.add(
            TextEdit::singleline(&mut self.query)
                .id(Id::unique("history-search"))
                .hint_text(app.t("history-search-hint"))
                .desired_width(f32::INFINITY)
                .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
        );
        if self.focus_search {
            response.request_focus();
            self.focus_search = false;
        }
    }

    /// Count line above the list, with the select-all and clear buttons.
    fn selection_bar(&mut self, ui: &mut Ui, app: &CraftApp, t: &Tokens) {
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            let count = num(self.entries.len() as u64);
            let key_text = if self.has_more {
                app.t_args("history-showing", &[("count", count)])
            } else {
                app.t_args("history-count", &[("count", count)])
            };
            ui.label(widgets::muted(t, key_text));
            if !self.entries.is_empty()
                && ui
                    .add(widgets::ghost_button(t, &app.t("history-select-all")).small())
                    .clicked()
            {
                let ids = self.ids();
                self.rows.select.select_all(&ids);
            }
            if !self.rows.select.is_empty()
                && ui
                    .add(widgets::ghost_button(t, &app.t("history-clear-selection")).small())
                    .clicked()
            {
                self.rows.select.clear();
            }
        });
    }

    /// Floating ink pill at the bottom of the list while rows are selected.
    fn floating_selection(&mut self, ui: &Ui, app: &CraftApp, t: &Tokens) {
        let selected = self.rows.select.len();
        if selected == 0 {
            return;
        }
        widgets::floating_bar(
            ui.ctx(),
            t,
            Id::unique("history-selection-bar"),
            ui.max_rect(),
            |ui| {
                ui.label(app.t_args("selection-count", &[("count", num(selected as u64))]));
                let label = app.t_args(
                    "history-delete-selected",
                    &[("count", num(selected as u64))],
                );
                if ui
                    .add(
                        widgets::danger_button(t, &label)
                            .small()
                            .icon(crate::icons::Icon::Trash),
                    )
                    .clicked()
                {
                    self.confirm = Some(Confirm::Selected);
                }
            },
        );
    }

    fn confirmation(&mut self, ui: &Ui, app: &mut CraftApp, t: &Tokens) {
        let Some(kind) = self.confirm else { return };
        let (title, body) = match kind {
            Confirm::Selected => {
                let count = num(self.rows.select.len() as u64);
                (
                    app.t_args("history-confirm-selected-title", &[("count", count)]),
                    app.t("history-confirm-selected-body"),
                )
            }
            Confirm::All => (
                app.t("history-confirm-all-title"),
                app.t("history-confirm-all-body"),
            ),
        };
        let Some(decision) = super::confirm_deletion(
            ui.ctx(),
            app,
            t,
            Id::unique("history-confirm"),
            &title,
            &body,
        ) else {
            return;
        };
        self.confirm = None;
        let Some(keep_stats) = decision else {
            return;
        };
        let storage = &app.shared.storage;
        let result = match kind {
            Confirm::Selected => {
                storage.delete_history(&self.rows.select.ids_in(&self.ids()), keep_stats)
            }
            Confirm::All => storage.delete_all_history(keep_stats),
        };
        match result {
            Ok(_) => {
                self.rows.select.clear();
                self.reload = true;
                app.data_changed();
            }
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    ids: &[HistoryId],
    index: usize,
    entry: &HistoryEntry,
    rows: &mut RowState,
) -> Option<RowAction> {
    let selected = rows.select.contains(&entry.id);
    let mut action = None;
    let time = format_local(entry.created_at_ms, &app.t("datetime-format"));
    ui.push_id(entry.id.0, |ui| {
        widgets::row_frame(t, selected).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(CONTROL_HEIGHT);
                let label = app.t_args("history-select-row", &[("time", time.clone().into())]);
                let cb = widgets::check_box(ui, t, selected, &label);
                if cb.clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        rows.select.select_range(ids, index);
                    } else {
                        rows.select.toggle(ids, index);
                    }
                }
                let time_response = ui.add(
                    egui::Label::new(widgets::small_muted(t, &time))
                        .selectable(false)
                        .sense(Sense::click()),
                );
                modifier_click(ui, rows, ids, index, &time_response);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if entry.audio_path.is_some() && entry.text.is_empty() {
                        if ui
                            .add(
                                widgets::primary_button(t, &app.t("history-retry"))
                                    .small()
                                    .icon(crate::icons::Icon::Refresh),
                            )
                            .clicked()
                        {
                            app.send(cv_domain::app::Command::RetryDictation(entry.id));
                        }
                        return;
                    }
                    if ui
                        .add(widgets::secondary_button(t, &app.t("common-edit")).small())
                        .clicked()
                    {
                        rows.editing = Some((entry.id, entry.text.clone()));
                    }
                    let copy_label = if app.is_copied(ui.ctx(), entry.id.0) {
                        app.t("common-copied")
                    } else {
                        app.t("common-copy")
                    };
                    if ui
                        .add(
                            widgets::secondary_button(t, &copy_label)
                                .small()
                                .icon(crate::icons::Icon::Copy),
                        )
                        .clicked()
                    {
                        app.copy_text(ui.ctx(), entry.id.0, &entry.text);
                    }
                });
            });

            let editing_this = rows.editing.as_ref().is_some_and(|(id, _)| *id == entry.id);
            if editing_this {
                action = edit_box(ui, app, t, rows, entry.id);
            } else {
                let shown = if entry.audio_path.is_some() && entry.text.is_empty() {
                    app.t("history-not-transcribed")
                } else {
                    entry.text.clone()
                };
                let color = if entry.text.is_empty() {
                    t.muted
                } else {
                    t.ink
                };
                let text_response = ui.add(
                    egui::Label::new(widgets::two_lines(&shown, color))
                        .selectable(false)
                        .sense(Sense::click()),
                );
                modifier_click(ui, rows, ids, index, &text_response);
            }

            if entry.raw_text != entry.text {
                original_section(ui, app, t, rows, entry);
            }
        });
    });
    ui.add_space(space::S);
    action
}

/// ⌘-click toggles and ⇧-click extends the selection from a click on row text.
fn modifier_click(
    ui: &Ui,
    rows: &mut RowState,
    ids: &[HistoryId],
    index: usize,
    response: &egui::Response,
) {
    if !response.clicked() {
        return;
    }
    let modifiers = ui.input(|i| i.modifiers);
    if modifiers.command {
        rows.select.toggle(ids, index);
    } else if modifiers.shift {
        rows.select.select_range(ids, index);
    }
}

fn edit_box(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    rows: &mut RowState,
    id: HistoryId,
) -> Option<RowAction> {
    let mut save = None;
    let mut cancel = false;
    if let Some((_, buffer)) = rows.editing.as_mut() {
        ui.add(
            TextEdit::multiline(buffer)
                .id(Id::unique(("history-edit", id.0)))
                .desired_width(f32::INFINITY)
                .desired_rows(3),
        );
        ui.horizontal(|ui| {
            let valid = !buffer.trim().is_empty();
            if ui
                .add_enabled(valid, widgets::primary_button(t, &app.t("common-save")))
                .clicked()
            {
                save = Some(buffer.clone());
            }
            if ui
                .add(widgets::secondary_button(t, &app.t("common-cancel")))
                .clicked()
            {
                cancel = true;
            }
        });
    }
    if cancel {
        rows.editing = None;
    }
    save.map(|text| RowAction::SaveEdit(id, text))
}

fn original_section(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    rows: &mut RowState,
    entry: &HistoryEntry,
) {
    let shown = rows.show_raw.contains(&entry.id);
    let label = if shown {
        app.t("history-hide-original")
    } else {
        app.t("history-show-original")
    };
    let toggle = Button::new(
        RichText::new(label)
            .size(theme::size::SMALL)
            .color(t.violet),
    )
    .frame(false);
    if ui.add(toggle).clicked() {
        if shown {
            rows.show_raw.remove(&entry.id);
        } else {
            rows.show_raw.insert(entry.id);
        }
    }
    if shown {
        ui.label(widgets::muted(t, &entry.raw_text));
    }
}
