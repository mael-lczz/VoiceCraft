//! Meetings: list grouped by day, multi-select, merge and delete, and the detail view.

pub(crate) mod audio;
pub(crate) mod chat;
mod correction;
mod detail;
pub mod export;
mod folders;
mod merge;
mod pdf;

use chrono::{Local, NaiveDate};
use cv_domain::MeetingId;
use cv_domain::app::Command;
use cv_storage::{Meeting, MeetingStatus};
use egui::{Align, Id, Layout, RichText, ScrollArea, Sense};
use egui::{TextEdit, Ui};

pub use self::chat::chat_suggestions;
use self::detail::DetailState;
pub use self::detail::MeetingTab;
use self::export::{DayLabel, day_label, duration_secs, format_clock, group_by_day};
use self::merge::MergeDialog;
use crate::app::CraftApp;
use crate::format::{format_local, num};
use crate::selection::{MultiSelect, fetch_limit, split_page};
use crate::theme::{self, CONTROL_HEIGHT, Tokens, size, space};
use crate::widgets;

/// Rows per page.
pub const PAGE_SIZE: usize = 50;

pub struct MeetingsView {
    query: String,
    applied_query: String,
    pages: usize,
    meetings: Vec<Meeting>,
    has_more: bool,
    loaded_version: Option<u64>,
    reload: bool,
    select: MultiSelect<MeetingId>,
    confirm_delete: bool,
    merge: Option<MergeDialog>,
    /// Meeting shown in the detail view.
    pub open: Option<MeetingId>,
    detail: DetailState,
    /// "Ask all meetings" is shown instead of the list.
    pub ask_all: bool,
    all_chat: Vec<cv_storage::ChatMessage>,
    all_chat_version: Option<u64>,
    all_box: chat::ChatBox,
    /// Meetings that have a recording (cached scan of the audio folder).
    audio: audio::AudioCache,
    folders: folders::FolderBar,
}

impl Default for MeetingsView {
    fn default() -> Self {
        Self {
            query: String::new(),
            applied_query: String::new(),
            pages: 1,
            meetings: Vec::new(),
            has_more: false,
            loaded_version: None,
            reload: true,
            select: MultiSelect::default(),
            confirm_delete: false,
            merge: None,
            open: None,
            detail: DetailState::default(),
            ask_all: false,
            all_chat: Vec::new(),
            all_chat_version: None,
            all_box: chat::ChatBox::default(),
            audio: audio::AudioCache::default(),
            folders: folders::FolderBar::default(),
        }
    }
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.meetings);
    if let Some(id) = app.requested_meeting.take() {
        cv_storage::diagnostic::log("panel", &format!("main window opens meeting {}", id.0));
        view.open = Some(id);
    }
    view.ui(ui, app);
    app.meetings = view;
}

impl MeetingsView {
    fn ids(&self) -> Vec<MeetingId> {
        self.meetings.iter().map(|m| m.id).collect()
    }

    fn load(&mut self, app: &mut CraftApp) {
        if self.query != self.applied_query {
            self.pages = 1;
        }
        let limit = fetch_limit(self.pages, PAGE_SIZE);
        match app
            .shared
            .storage
            .list_meetings_in(Some(&self.query), self.folders.filter, limit, 0)
        {
            Ok(mut rows) => {
                self.has_more = split_page(&mut rows, self.pages, PAGE_SIZE);
                self.meetings = rows;
                let ids = self.ids();
                self.select.retain_existing(&ids);
            }
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        self.applied_query = self.query.clone();
        self.loaded_version = Some(app.state.data_version);
        self.reload = false;
    }

    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        if app.state.meeting.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
        }
        if let Some(id) = self.open {
            if detail::show(ui, app, &mut self.detail, id) {
                self.open = None;
                self.reload = true;
            }
            return;
        }
        let t = theme::tokens(ui.ctx());
        if self.ask_all {
            self.ask_all_view(ui, app, &t);
            return;
        }
        if self.folders.refresh(app) {
            self.reload = true;
        }
        if self.reload
            || self.loaded_version != Some(app.state.data_version)
            || self.query != self.applied_query
        {
            self.load(app);
        }
        self.audio.refresh(app, false);

        self.header(ui, app, &t);
        if self.folders.show(ui, app, &t) {
            self.pages = 1;
            self.select.clear();
            self.reload = true;
        }
        ui.add(
            TextEdit::singleline(&mut self.query)
                .id(Id::unique("meetings-search"))
                .hint_text(app.t("meetings-search-hint"))
                .desired_width(f32::INFINITY)
                .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
        );
        self.selection_bar(ui, app, &t);

        let mut open = None;
        ScrollArea::vertical()
            .id_salt("meetings-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.meetings.is_empty() {
                    let title = if self.folders.filter.is_some() && self.applied_query.is_empty() {
                        app.t("meetings-folder-empty")
                    } else if self.applied_query.is_empty() {
                        app.t("meetings-empty")
                    } else {
                        app.t("meetings-empty-search")
                    };
                    widgets::empty_state(ui, &t, &title, None);
                }
                open = self.rows(ui, app, &t);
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
                ui.add_space(if self.select.is_empty() {
                    space::L
                } else {
                    space::XXL * 2.0
                });
            });
        self.floating_selection(ui, app, &t);
        if open.is_some() {
            self.open = open;
        }

        self.delete_dialog(ui, app, &t);
        self.folders.dialogs(ui, app, &t);
        merge::show(ui, app, self, &t);
    }

    fn header(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
        widgets::page_title(ui, t, &app.t("title-meetings"));
        ui.add_space(space::S);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(space::S, space::S);
            {
                if let Some(live) = app.state.meeting.clone() {
                    if ui
                        .add(widgets::secondary_button(t, &app.t("meetings-open-live")))
                        .clicked()
                    {
                        self.open = Some(live.id);
                    }
                    let secs = live.elapsed_ms(export::now_unix_ms()) / 1000;
                    let time = format_clock(secs);
                    if live.is_paused() {
                        let text = app.t_args("meetings-paused", &[("time", time.into())]);
                        ui.label(RichText::new(text).color(t.muted).family(theme::semibold()));
                    } else {
                        let text = app.t_args("meetings-recording", &[("time", time.into())]);
                        ui.label(
                            RichText::new(text)
                                .color(t.danger_text)
                                .family(theme::semibold()),
                        );
                        widgets::pulse_dot(ui, t);
                    }
                } else if ui
                    .add(
                        widgets::primary_button(t, &app.t("meetings-start"))
                            .icon(crate::icons::Icon::Record),
                    )
                    .clicked()
                {
                    app.send(Command::StartMeeting);
                }
                if ui
                    .add(
                        widgets::secondary_button(t, &app.t("meetings-ask-all"))
                            .icon(crate::icons::Icon::Chat),
                    )
                    .clicked()
                {
                    self.ask_all = true;
                    self.all_box.focus = true;
                }
            }
        });
        ui.add_space(space::S);
    }

    /// Questions about all meetings at once, answered from the most related ones.
    fn ask_all_view(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
        if self.all_chat_version != Some(app.state.data_version) {
            match app.shared.storage.list_global_chat() {
                Ok(list) => self.all_chat = list,
                Err(_) => app.notice = Some(app.t("common-error-generic")),
            }
            self.all_chat_version = Some(app.state.data_version);
        }
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            if ui
                .add(
                    widgets::secondary_button(t, &app.t("meetings-back"))
                        .icon(crate::icons::Icon::Back),
                )
                .clicked()
            {
                self.ask_all = false;
            }
            ui.add_space(space::S);
            widgets::page_title(ui, t, &app.t("title-ask-all"));
        });
        ui.add_space(space::M);
        let answering = match &app.state.ai {
            Some(cv_domain::app::AiTask::AnsweringAll { partial }) => Some(partial.clone()),
            _ => None,
        };
        let data = chat::ChatData {
            scope: 0,
            messages: &self.all_chat,
            answering,
            empty_body: app.t("meetings-ask-all-empty-body"),
            clear_body: app.t("meetings-ask-all-clear-body"),
            hint: app.t("meetings-ask-all-hint"),
            compact: false,
        };
        match chat::show(ui, app, t, &mut self.all_box, &data) {
            Some(chat::ChatEvent::Send(question)) => app.send(Command::AskAllMeetings(question)),
            Some(chat::ChatEvent::Clear) => app.send(Command::ClearAllMeetingsChat),
            None => {}
        }
    }

    /// Selected ids that may be deleted or merged (never the meeting being recorded).
    fn actionable(&self, app: &CraftApp) -> (Vec<MeetingId>, bool) {
        let live = app.state.meeting.as_ref().map(|m| m.id);
        let selected = self.select.ids_in(&self.ids());
        let excluded = live.is_some_and(|id| selected.contains(&id));
        (
            selected
                .into_iter()
                .filter(|id| Some(*id) != live)
                .collect(),
            excluded,
        )
    }

    /// Count line above the list; a note while the meeting in progress is selected.
    fn selection_bar(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            let count = num(self.meetings.len() as u64);
            ui.label(widgets::muted(
                t,
                app.t_args("meetings-count", &[("count", count)]),
            ));
            if self.select.is_empty() {
                return;
            }
            let (_, excluded) = self.actionable(app);
            if excluded {
                ui.label(widgets::small_muted(t, app.t("meetings-live-excluded")));
            }
        });
    }

    /// Floating ink pill at the bottom of the list while rows are selected.
    fn floating_selection(&mut self, ui: &Ui, app: &mut CraftApp, t: &Tokens) {
        let selected = self.select.len();
        if selected == 0 {
            return;
        }
        let (ids, _) = self.actionable(app);
        let mut merge = false;
        let mut delete = false;
        let mut clear = false;
        let folders = &mut self.folders;
        widgets::floating_bar(
            ui.ctx(),
            t,
            Id::unique("meetings-selection-bar"),
            ui.max_rect(),
            |ui| {
                // The count is also the button that deselects everything.
                let count = app.t_args("selection-count", &[("count", num(selected as u64))]);
                if ui
                    .add(widgets::bar_button(t, &count).icon(crate::icons::Icon::Close))
                    .on_hover_text(app.t("selection-clear-all"))
                    .clicked()
                {
                    clear = true;
                }
                let merge_label = app.t_args(
                    "meetings-merge-selected",
                    &[("count", num(ids.len() as u64))],
                );
                if ui
                    .add_enabled(ids.len() >= 2, widgets::bar_button(t, &merge_label))
                    .clicked()
                {
                    merge = true;
                }
                folders.move_menu(ui, app, t, &ids);
                let delete_label = app.t_args(
                    "meetings-delete-selected",
                    &[("count", num(ids.len() as u64))],
                );
                if ui
                    .add_enabled(
                        !ids.is_empty(),
                        widgets::danger_button(t, &delete_label).small(),
                    )
                    .clicked()
                {
                    delete = true;
                }
            },
        );
        if clear {
            self.select.clear();
        } else if merge {
            self.merge = Some(MergeDialog::new(app, ids));
        } else if delete {
            self.confirm_delete = true;
        }
    }

    /// Draws the rows grouped by day, each merged meeting framing the meetings it was made from;
    /// returns the meeting to open, if a row asked for it.
    fn rows(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) -> Option<MeetingId> {
        let tree = merge_tree(&self.meetings);
        // Selection ranges (shift-click) follow the order on screen.
        let mut order = Vec::with_capacity(self.meetings.len());
        flatten(&tree, &mut order);
        let ids: Vec<MeetingId> = order.iter().map(|&i| self.meetings[i].id).collect();
        let mut ctx = RowsCtx {
            ids: &ids,
            order: &order,
            live: app.state.meeting.as_ref().map(|m| m.id),
            open: None,
            meetings: &self.meetings,
            audio: &self.audio,
            folders: (self.folders.filter.is_none()).then_some(&self.folders),
        };
        let today = Local::now().date_naive();
        let days: Vec<NaiveDate> = tree
            .iter()
            .map(|e| local_day(self.meetings[e.index].started_at_ms))
            .collect();
        for (day, range) in group_by_day(&days) {
            let heading = match day_label(day, today) {
                DayLabel::Today => app.t("meetings-day-today"),
                DayLabel::Yesterday => app.t("meetings-day-yesterday"),
                DayLabel::Date(d) => d.format(&app.t("date-format")).to_string(),
            };
            ui.add_space(space::S);
            ui.label(
                RichText::new(heading)
                    .size(size::SMALL)
                    .family(theme::semibold())
                    .color(t.muted),
            );
            ui.add_space(space::XS);
            for entry in &tree[range] {
                draw_entry(ui, app, t, entry, &mut ctx, &mut self.select);
                ui.add_space(space::S);
            }
        }
        ctx.open
    }

    fn delete_dialog(&mut self, ui: &Ui, app: &mut CraftApp, t: &Tokens) {
        if !self.confirm_delete {
            return;
        }
        let (ids, excluded) = self.actionable(app);
        let title = app.t_args(
            "meetings-confirm-delete-title",
            &[("count", num(ids.len() as u64))],
        );
        let mut body = app.t("meetings-confirm-delete-body");
        if excluded {
            body.push(' ');
            body.push_str(&app.t("meetings-live-excluded"));
        }
        let Some(decision) = super::confirm_deletion(
            ui.ctx(),
            app,
            t,
            Id::unique("meetings-delete-confirm"),
            &title,
            &body,
        ) else {
            return;
        };
        self.confirm_delete = false;
        let Some(keep_stats) = decision else {
            return;
        };
        match app.shared.storage.delete_meetings(&ids, keep_stats) {
            Ok(_) => {
                for id in &ids {
                    cv_storage::audio::delete_audio(&app.shared.paths, *id);
                }
                self.audio.invalidate();
                self.select.clear();
                self.reload = true;
                app.data_changed();
            }
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
    }
}

fn local_day(ms: i64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|utc| utc.with_timezone(&Local).date_naive())
        .unwrap_or_default()
}

pub(super) fn status_text(app: &CraftApp, status: MeetingStatus) -> String {
    match status {
        MeetingStatus::Recording => app.t("meetings-status-recording"),
        MeetingStatus::Transcribing => app.t("meetings-status-transcribing"),
        MeetingStatus::Done => app.t("meetings-status-done"),
        MeetingStatus::Failed => app.t("meetings-status-failed"),
    }
}

pub(super) fn display_title(app: &CraftApp, meeting: &Meeting) -> String {
    if meeting.title.trim().is_empty() {
        app.t("meeting-default-title")
    } else {
        meeting.title.clone()
    }
}

/// One-line details: time, duration, status, merged marker.
pub(super) fn meta_line(app: &CraftApp, meeting: &Meeting, live: bool) -> String {
    let mut parts = vec![format_local(meeting.started_at_ms, &app.t("time-format"))];
    if let Some(secs) = duration_secs(meeting) {
        parts.push(format_clock(secs));
    }
    let status = if live {
        MeetingStatus::Recording
    } else {
        meeting.status
    };
    parts.push(status_text(app, status));
    if !meeting.merged_from.is_empty() {
        parts.push(app.t("meetings-merged-marker"));
    }
    parts.join(" · ")
}

/// One meeting, or a merged meeting framing its parts.
fn draw_entry(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    entry: &Entry,
    ctx: &mut RowsCtx<'_>,
    select: &mut MultiSelect<MeetingId>,
) {
    let Some(meeting) = ctx.meetings.get(entry.index) else {
        return;
    };
    let position = ctx
        .order
        .iter()
        .position(|&i| i == entry.index)
        .unwrap_or(0);
    let has_audio = ctx.audio.has(meeting.id);
    let folder = ctx
        .folders
        .zip(meeting.folder)
        .and_then(|(bar, id)| bar.name(id));
    let row = (meeting, ctx.live, has_audio, folder);
    if entry.children.is_empty() {
        if draw_row(ui, app, t, ctx.ids, position, row, select) {
            ctx.open = Some(meeting.id);
        }
        return;
    }
    let selected = select.contains(&meeting.id);
    let parts: Vec<&Meeting> = entry
        .children
        .iter()
        .filter_map(|c| ctx.meetings.get(c.index))
        .collect();
    let meta = group_meta_line(app, meeting, &parts);
    let tag = app.t_args(
        "meetings-merge-parts",
        &[("count", num(parts.len() as u64))],
    );
    let mut open = false;
    ui.push_id(("merge-group", meeting.id.0), |ui| {
        merge_group_frame(t).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The merged meeting is the header of the frame.
            header_frame(t, selected).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let shown = RowShown {
                    meta: &meta,
                    tag: Some(&tag),
                    folder,
                    has_audio,
                    title_size: size::HEADING,
                };
                open = row_contents(ui, app, t, (ctx.ids, position), meeting, &shown, select);
            });
            ui.add_space(space::XS);
            for (n, child) in entry.children.iter().enumerate() {
                if n > 0 {
                    ui.add_space(space::S);
                }
                draw_entry(ui, app, t, child, ctx, select);
            }
        });
    });
    if open {
        ctx.open = Some(meeting.id);
    }
}

/// Draws one row (no gap under it); `(meeting, live meeting, has a recording, folder)`. `index` is the
/// row's place in `ids` (the order on screen). Returns whether to open it.
fn draw_row(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    ids: &[MeetingId],
    index: usize,
    (meeting, live, has_audio, folder): (&Meeting, Option<MeetingId>, bool, Option<&str>),
    select: &mut MultiSelect<MeetingId>,
) -> bool {
    let selected = select.contains(&meeting.id);
    let meta = meta_line(app, meeting, live == Some(meeting.id));
    let mut open = false;
    ui.push_id(meeting.id.0, |ui| {
        widgets::row_frame(t, selected).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let shown = RowShown {
                meta: &meta,
                tag: None,
                folder,
                has_audio,
                title_size: size::BODY,
            };
            open = row_contents(ui, app, t, (ids, index), meeting, &shown, select);
        });
    });
    open
}

/// What a row shows besides the title.
struct RowShown<'a> {
    meta: &'a str,
    /// Lilac tag before the buttons (merged meetings: how many parts).
    tag: Option<&'a str>,
    /// Folder of the meeting, when the list shows all folders.
    folder: Option<&'a str>,
    has_audio: bool,
    title_size: f32,
}

/// Check box, title, details and Open button of a row. Returns whether to open it.
fn row_contents(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    (ids, index): (&[MeetingId], usize),
    meeting: &Meeting,
    shown: &RowShown<'_>,
    select: &mut MultiSelect<MeetingId>,
) -> bool {
    let selected = select.contains(&meeting.id);
    let title = display_title(app, meeting);
    let mut open = false;
    ui.horizontal(|ui| {
        ui.set_min_height(CONTROL_HEIGHT);
        let label = app.t_args("meetings-select-row", &[("title", title.clone().into())]);
        let cb = widgets::check_box(ui, t, selected, &label);
        if cb.clicked() {
            if ui.input(|i| i.modifiers.shift) {
                select.select_range(ids, index);
            } else {
                select.toggle(ids, index);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(widgets::secondary_button(t, &app.t("meetings-open")).small())
                .clicked()
            {
                open = true;
            }
            if shown.has_audio {
                widgets::tag(ui, t, &app.t("meetings-audio-tag"), widgets::TagKind::Lilac);
            }
            if let Some(tag) = shown.tag {
                widgets::tag(ui, t, tag, widgets::TagKind::Lilac);
            }
            if let Some(folder) = shown.folder {
                widgets::tag(ui, t, folder, widgets::TagKind::Mint);
            }
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(width, CONTROL_HEIGHT),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let title_response = ui.add(
                        egui::Label::new(
                            RichText::new(&title)
                                .size(shown.title_size)
                                .family(theme::semibold())
                                .color(t.ink),
                        )
                        .truncate()
                        .selectable(false)
                        .sense(Sense::click()),
                    );
                    let meta_response = ui.add(
                        egui::Label::new(widgets::small_muted(t, shown.meta))
                            .truncate()
                            .selectable(false)
                            .sense(Sense::click()),
                    );
                    for response in [title_response, meta_response] {
                        if !response.clicked() {
                            continue;
                        }
                        let modifiers = ui.input(|i| i.modifiers);
                        if modifiers.command {
                            select.toggle(ids, index);
                        } else if modifiers.shift {
                            select.select_range(ids, index);
                        } else {
                            open = true;
                        }
                    }
                },
            );
        });
    });
    open
}

/// Frame around a merged meeting and its parts: a soft violet wash and border.
fn merge_group_frame(t: &Tokens) -> egui::Frame {
    egui::Frame::new()
        .fill(t.violet.gamma_multiply(if t.dark { 0.10 } else { 0.07 }))
        .stroke(egui::Stroke::new(
            theme::BORDER_WIDTH,
            t.violet.gamma_multiply(0.45),
        ))
        .corner_radius(theme::radius::HERO)
        .inner_margin(egui::Margin::same(space::S as i8))
}

/// Header of a merge frame: no card of its own, lilac while selected.
fn header_frame(t: &Tokens, selected: bool) -> egui::Frame {
    egui::Frame::new()
        .fill(if selected {
            t.lilac
        } else {
            egui::Color32::TRANSPARENT
        })
        .corner_radius(theme::radius::CARD)
        .inner_margin(egui::Margin::symmetric(
            (space::L - space::S) as i8,
            space::XS as i8,
        ))
}

/// Details of a merged meeting: time, total length of its parts, status.
fn group_meta_line(app: &CraftApp, meeting: &Meeting, parts: &[&Meeting]) -> String {
    let mut line = vec![format_local(meeting.started_at_ms, &app.t("time-format"))];
    let total: Option<u64> = parts.iter().map(|m| duration_secs(m)).sum();
    if let Some(secs) = total {
        line.push(format_clock(secs));
    }
    line.push(status_text(app, meeting.status));
    line.join(" · ")
}

/// A meeting in the list, with the meetings a merge was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    /// Index in the loaded meetings.
    index: usize,
    /// Parts of a merged meeting, oldest first.
    children: Vec<Entry>,
}

/// Where the rows of one draw pass stand.
struct RowsCtx<'a> {
    /// Ids in the order on screen.
    ids: &'a [MeetingId],
    /// Loaded indices in the order on screen.
    order: &'a [usize],
    live: Option<MeetingId>,
    open: Option<MeetingId>,
    meetings: &'a [Meeting],
    audio: &'a audio::AudioCache,
    /// Folders, to tag each row with its own (not when the list shows one folder).
    folders: Option<&'a folders::FolderBar>,
}

/// Puts each loaded meeting a merge was made from inside that merge. A meeting used by
/// several merges goes to the newest one; merges of merges nest. Top-level entries keep the
/// list order.
fn merge_tree(meetings: &[Meeting]) -> Vec<Entry> {
    let index_of: std::collections::HashMap<MeetingId, usize> = meetings
        .iter()
        .enumerate()
        .map(|(i, m)| (m.id, i))
        .collect();
    let mut parent: Vec<Option<usize>> = vec![None; meetings.len()];
    // Newest merge first (merges get bigger ids than what they were made from).
    let mut merges: Vec<usize> = (0..meetings.len())
        .filter(|&i| !meetings[i].merged_from.is_empty())
        .collect();
    merges.sort_by_key(|&i| std::cmp::Reverse(meetings[i].id));
    for &m in &merges {
        for source in &meetings[m].merged_from {
            let Some(&child) = index_of.get(source) else {
                continue;
            };
            // Sources are older than the merge, so this can never loop.
            if child != m && parent[child].is_none() && meetings[child].id < meetings[m].id {
                parent[child] = Some(m);
            }
        }
    }
    fn build(meetings: &[Meeting], parent: &[Option<usize>], index: usize) -> Entry {
        let mut children: Vec<usize> = (0..meetings.len())
            .filter(|&c| parent[c] == Some(index))
            .collect();
        children.sort_by_key(|&c| (meetings[c].started_at_ms, meetings[c].id));
        Entry {
            index,
            children: children
                .into_iter()
                .map(|c| build(meetings, parent, c))
                .collect(),
        }
    }
    (0..meetings.len())
        .filter(|&i| parent[i].is_none())
        .map(|i| build(meetings, &parent, i))
        .collect()
}

/// Indices in the order on screen.
fn flatten(entries: &[Entry], out: &mut Vec<usize>) {
    for entry in entries {
        out.push(entry.index);
        flatten(&entry.children, out);
    }
}

impl MeetingsView {
    /// Last loaded meeting (used by the development snapshot tour).
    pub fn last_meeting_id(&self) -> Option<MeetingId> {
        self.meetings.last().map(|m| m.id)
    }

    /// Selects every row and optionally opens the merge dialog (development snapshot tour).
    pub fn tour_select_all(&mut self, app: &mut CraftApp, merge: bool) {
        let ids = self.ids();
        self.select.select_all(&ids);
        if merge {
            self.merge = Some(MergeDialog::new(app, ids));
        }
    }

    /// Opens a meeting on a given tab (global search).
    pub fn open_at(&mut self, id: MeetingId, tab: MeetingTab) {
        self.open = Some(id);
        self.detail.request_tab(id, tab);
    }

    /// Shows a given tab of the open meeting (development snapshot tour).
    pub fn tour_tab(&mut self, tab: MeetingTab) {
        self.detail.tour_tab(tab);
    }

    /// Opens the correction of the second transcript line, with a vocabulary offer
    /// (development snapshot tour).
    pub fn tour_line_edit(&mut self) {
        self.detail.tour_line_edit();
    }

    /// First loaded meeting (used by the development snapshot tour).
    pub fn first_meeting_id(&self) -> Option<MeetingId> {
        self.meetings.first().map(|m| m.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meeting(id: i64, started: i64, merged_from: &[i64]) -> Meeting {
        Meeting {
            id: MeetingId(id),
            title: format!("m{id}"),
            started_at_ms: started,
            ended_at_ms: Some(started + 10),
            status: MeetingStatus::Done,
            my_notes: String::new(),
            summary: None,
            summary_prompt_id: None,
            summary_language: None,
            merged_from: merged_from.iter().map(|&i| MeetingId(i)).collect(),
            folder: None,
            summary_error: None,
        }
    }

    fn shape(entries: &[Entry], meetings: &[Meeting]) -> Vec<(i64, Vec<i64>)> {
        entries
            .iter()
            .map(|e| {
                (
                    meetings[e.index].id.0,
                    e.children.iter().map(|c| meetings[c.index].id.0).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn merged_meetings_frame_their_parts_oldest_first() {
        // As listed: newest first, the merge right above its oldest part.
        let meetings = [
            meeting(4, 400, &[]),
            meeting(3, 300, &[]),
            meeting(9, 100, &[1, 2, 3, 4]),
            meeting(2, 200, &[]),
            meeting(1, 100, &[]),
            meeting(0, 50, &[]),
        ];
        let tree = merge_tree(&meetings);
        assert_eq!(
            shape(&tree, &meetings),
            [(9, vec![1, 2, 3, 4]), (0, vec![])]
        );
        let mut order = Vec::new();
        flatten(&tree, &mut order);
        let ids: Vec<i64> = order.iter().map(|&i| meetings[i].id.0).collect();
        assert_eq!(ids, [9, 1, 2, 3, 4, 0]);
    }

    #[test]
    fn a_part_goes_to_the_newest_merge_and_merges_nest() {
        let meetings = [
            meeting(12, 100, &[10, 3]),
            meeting(11, 100, &[1, 2]),
            meeting(10, 100, &[1, 2]),
            meeting(3, 300, &[]),
            meeting(2, 200, &[]),
            meeting(1, 100, &[]),
        ];
        let tree = merge_tree(&meetings);
        // 11 was made after 10 from the same parts: it gets them; 12 frames 10 and 3.
        assert_eq!(
            shape(&tree, &meetings),
            [(12, vec![10, 3]), (11, vec![1, 2])]
        );
        assert!(tree[0].children[0].children.is_empty());
    }

    #[test]
    fn missing_parts_leave_the_merge_alone() {
        let meetings = [meeting(9, 100, &[1, 2]), meeting(5, 50, &[])];
        let tree = merge_tree(&meetings);
        assert_eq!(shape(&tree, &meetings), [(9, vec![]), (5, vec![])]);
    }
}
