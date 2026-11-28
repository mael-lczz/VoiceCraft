//! Global search (⌘K): one window that searches dictations, meetings (title, summary, notes,
//! transcript) and chats. ↑ ↓ to move, Enter to open, Esc to close.

use cv_storage::{HitKind, SearchHit};
use egui::{Context, Id, Key, Modal, RichText, ScrollArea, Sense, TextEdit, vec2};

use crate::app::{CraftApp, Section};
use crate::format::format_local;
use crate::icons::{self, Icon};
use crate::theme::{self, CONTROL_HEIGHT, Tokens, size, space};
use crate::views::meetings::MeetingTab;
use crate::widgets;

const PER_KIND: usize = 8;

#[derive(Debug, Default)]
pub struct SearchView {
    pub open: bool,
    query: String,
    searched: String,
    hits: Vec<SearchHit>,
    selected: usize,
    focus: bool,
}

impl SearchView {
    /// Opens the window with a query (development snapshot tour).
    pub fn tour(&mut self, query: &str) {
        self.show_window();
        self.query = query.to_owned();
    }

    pub fn show_window(&mut self) {
        self.open = true;
        self.focus = true;
        self.selected = 0;
    }
}

fn icon_of(kind: HitKind) -> Icon {
    match kind {
        HitKind::Dictation(_) => Icon::Mic,
        HitKind::MeetingTitle(_) | HitKind::MeetingNotes(_) => Icon::Meetings,
        HitKind::MeetingSummary(_) => Icon::Sparkles,
        HitKind::MeetingTranscript(_) => Icon::File,
        HitKind::MeetingChat(_) | HitKind::AllMeetingsChat => Icon::Chat,
    }
}

fn kind_key(kind: HitKind) -> &'static str {
    match kind {
        HitKind::Dictation(_) => "search-kind-dictation",
        HitKind::MeetingTitle(_) => "search-kind-meeting",
        HitKind::MeetingSummary(_) => "search-kind-summary",
        HitKind::MeetingNotes(_) => "search-kind-notes",
        HitKind::MeetingTranscript(_) => "search-kind-transcript",
        HitKind::MeetingChat(_) => "search-kind-chat",
        HitKind::AllMeetingsChat => "search-kind-all-chat",
    }
}

/// Opens the place a result comes from.
fn open_hit(app: &mut CraftApp, kind: HitKind) {
    let tab = match kind {
        HitKind::Dictation(_) => {
            app.section = Section::History;
            return;
        }
        HitKind::AllMeetingsChat => {
            app.section = Section::Meetings;
            app.meetings.open = None;
            app.meetings.ask_all = true;
            return;
        }
        HitKind::MeetingTitle(id) | HitKind::MeetingSummary(id) => (id, MeetingTab::Summary),
        HitKind::MeetingNotes(id) => (id, MeetingTab::Notes),
        HitKind::MeetingTranscript(id) => (id, MeetingTab::Transcript),
        HitKind::MeetingChat(id) => (id, MeetingTab::Chat),
    };
    app.section = Section::Meetings;
    app.meetings.ask_all = false;
    app.meetings.open_at(tab.0, tab.1);
}

pub fn show(ctx: &Context, app: &mut CraftApp) {
    if !app.search.open {
        return;
    }
    let mut view = std::mem::take(&mut app.search);
    view.window(ctx, app);
    app.search = view;
}

impl SearchView {
    fn window(&mut self, ctx: &Context, app: &mut CraftApp) {
        let t = theme::tokens(ctx);
        if self.query != self.searched {
            self.hits = app
                .shared
                .storage
                .search_all(&self.query, PER_KIND)
                .unwrap_or_default();
            self.hits.sort_by_key(|h| std::cmp::Reverse(h.at_ms));
            self.searched = self.query.clone();
            self.selected = 0;
        }
        let (down, up, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
            )
        });
        if down && self.selected + 1 < self.hits.len() {
            self.selected += 1;
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        let mut chosen = enter
            .then(|| self.hits.get(self.selected).map(|h| h.kind))
            .flatten();

        let response = Modal::new(Id::unique("global-search"))
            .frame(widgets::modal_frame(&t))
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Search, 20.0, t.muted);
                    let field = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id(Id::unique("global-search-field"))
                            .hint_text(app.t("search-hint"))
                            .desired_width(f32::INFINITY)
                            .min_size(vec2(0.0, CONTROL_HEIGHT))
                            .font(egui::FontId::new(
                                size::HEADING,
                                egui::FontFamily::Proportional,
                            )),
                    );
                    if std::mem::take(&mut self.focus) {
                        field.request_focus();
                    }
                });
                ui.add_space(space::S);
                if self.query.trim().chars().count() < 2 {
                    ui.label(widgets::small_muted(&t, app.t("search-intro")));
                    return;
                }
                if self.hits.is_empty() {
                    ui.label(widgets::muted(&t, app.t("search-none")));
                    return;
                }
                ScrollArea::vertical()
                    .max_height(420.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (index, hit) in self.hits.iter().enumerate() {
                            if result_row(ui, app, &t, hit, index == self.selected).clicked() {
                                chosen = Some(hit.kind);
                            }
                        }
                    });
                ui.add_space(space::XS);
                ui.label(widgets::small_muted(&t, app.t("search-keys")));
            });
        if response.should_close() {
            self.open = false;
        }
        if let Some(kind) = chosen {
            self.open = false;
            open_hit(app, kind);
        }
    }
}

/// A snippet without Markdown marks (`**`, `#`, backticks, list dashes).
fn plain_snippet(text: &str) -> String {
    let no_marks: String = text
        .replace("**", "")
        .replace("__", "")
        .chars()
        .filter(|c| !matches!(c, '#' | '`' | '*'))
        .collect();
    no_marks
        .split_whitespace()
        .filter(|w| *w != "-")
        .collect::<Vec<_>>()
        .join(" ")
}

fn result_row(
    ui: &mut egui::Ui,
    app: &CraftApp,
    t: &Tokens,
    hit: &SearchHit,
    selected: bool,
) -> egui::Response {
    let frame = widgets::row_frame(t, selected).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            icons::show(ui, icon_of(hit.kind), 18.0, t.violet);
            ui.vertical(|ui| {
                let date = format_local(hit.at_ms, &app.t("datetime-format"));
                let head = if hit.title.is_empty() {
                    format!("{} · {date}", app.t(kind_key(hit.kind)))
                } else {
                    format!("{} · {} · {date}", app.t(kind_key(hit.kind)), hit.title)
                };
                ui.label(
                    RichText::new(head)
                        .size(size::SMALL)
                        .family(theme::semibold())
                        .color(t.muted),
                );
                if !hit.snippet.is_empty() {
                    let clean = plain_snippet(&hit.snippet);
                    ui.add(egui::Label::new(RichText::new(clean).color(t.ink)).wrap());
                }
            });
        });
    });
    ui.add_space(space::XS);
    frame
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    #[test]
    fn snippets_lose_markdown_marks() {
        assert_eq!(
            super::plain_snippet("…**plan**: ready. ## Decisions - The *legal* review"),
            "…plan: ready. Decisions The legal review"
        );
    }
}
