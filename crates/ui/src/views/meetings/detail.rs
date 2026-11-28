//! Meeting detail: title, the live recording controls, then four tabs — transcript, summary,
//! my notes and chat (questions about the meeting, answered by the AI provider).

use cv_domain::app::{AiTask, Command};
use cv_domain::{MeetingId, PromptId};
use cv_storage::{ChatMessage, Meeting, MeetingStatus, Prompt, PromptKind, Segment, SegmentSource};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, FontId, Id, Key, Layout, Margin, RichText, ScrollArea, TextEdit, Ui, vec2};

use super::export::{self, ExportLabels, elapsed_secs, format_clock};
use super::{display_title, meta_line};
use crate::app::CraftApp;
use crate::format::{format_local, num};
use crate::markdown;
use crate::theme::{self, CONTROL_HEIGHT, Tokens, size, space};
use crate::views::ai_failure_text;
use crate::views::settings::prompt_option_label;
use crate::widgets;

/// Ids for the "Copied" feedback of the two copy buttons (history rows use positive ids).
const COPY_MARKDOWN: i64 = -1;
const COPY_TRANSCRIPT: i64 = -2;
const COPY_SUMMARY: i64 = -3;
/// Chat answers use `-(CHAT_COPY_BASE + message id)`.
const CHAT_COPY_BASE: i64 = 100;

/// The tabs of a meeting, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingTab {
    Transcript,
    Summary,
    Notes,
    Chat,
}

impl MeetingTab {
    pub const ALL: [Self; 4] = [Self::Transcript, Self::Summary, Self::Notes, Self::Chat];

    fn label_key(self) -> &'static str {
        match self {
            Self::Transcript => "meetings-transcript",
            Self::Summary => "meetings-summary",
            Self::Notes => "meetings-my-notes",
            Self::Chat => "meetings-chat",
        }
    }

    /// Tab shown when a meeting opens: the summary when there is one, else the transcript.
    fn initial(meeting: &Meeting, live: bool) -> Self {
        let has_summary = meeting
            .summary
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        if has_summary && !live {
            Self::Summary
        } else {
            Self::Transcript
        }
    }
}

#[derive(Default)]
pub struct DetailState {
    id: Option<MeetingId>,
    meeting: Option<Meeting>,
    segments: Vec<Segment>,
    missing: bool,
    title: String,
    saved_title: String,
    notes: String,
    saved_notes: String,
    prompts: Vec<Prompt>,
    prompt: Option<PromptId>,
    loaded_key: Option<(u64, bool)>,
    /// A summary was asked from this view, so a failure belongs to it.
    summary_requested: bool,
    /// A chat question was asked from this view, so a failure belongs to it.
    chat_requested: bool,
    tab: Option<MeetingTab>,
    chat: Vec<ChatMessage>,
    question: String,
    confirm_clear_chat: bool,
    focus_question: bool,
}

impl DetailState {
    fn load(&mut self, app: &mut CraftApp, id: MeetingId) {
        if self.id != Some(id) {
            *self = Self {
                id: Some(id),
                ..Self::default()
            };
        }
        let done_here = matches!(&app.state.ai, Some(AiTask::Done { meeting }) if *meeting == id);
        let key = (app.state.data_version, done_here);
        if self.loaded_key == Some(key) {
            return;
        }
        self.loaded_key = Some(key);
        let storage = &app.shared.storage;
        match storage.get_meeting(id) {
            Ok(meeting) => {
                self.missing = false;
                // Keep what the user is typing: only follow the stored text when unedited.
                if self.title == self.saved_title {
                    self.title = meeting.title.clone();
                }
                if self.notes == self.saved_notes {
                    self.notes = meeting.my_notes.clone();
                }
                self.saved_title = meeting.title.clone();
                self.saved_notes = meeting.my_notes.clone();
                self.meeting = Some(meeting);
            }
            Err(_) => {
                self.missing = true;
                self.meeting = None;
            }
        }
        match storage.list_segments(id) {
            Ok(segments) => self.segments = segments,
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        match storage.list_chat(id) {
            Ok(chat) => self.chat = chat,
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        if self.prompts.is_empty() {
            match app.shared.storage.list_prompts(PromptKind::Summary) {
                Ok(list) => {
                    let configured = app.settings.meetings.summary_prompt_id;
                    self.prompt = configured
                        .filter(|p| list.iter().any(|x| x.id == *p))
                        .or_else(|| list.iter().find(|p| p.is_default).map(|p| p.id));
                    self.prompts = list;
                }
                Err(_) => app.notice = Some(app.t("common-error-generic")),
            }
        }
    }

    /// Shows a given tab (development snapshot tour).
    pub fn tour_tab(&mut self, tab: MeetingTab) {
        self.tab = Some(tab);
    }

    /// Saves the title and the notes once the user left the field.
    fn save_edits(&mut self, app: &mut CraftApp, title_focus: bool, notes_focus: bool) {
        let Some(id) = self.id else { return };
        if !title_focus && self.title != self.saved_title {
            if self.title.trim().is_empty() {
                self.title = self.saved_title.clone();
            } else {
                match app
                    .shared
                    .storage
                    .update_meeting_title(id, self.title.trim())
                {
                    Ok(()) => self.saved_title = self.title.clone(),
                    Err(_) => app.notice = Some(app.t("common-error-generic")),
                }
            }
        }
        if !notes_focus && self.notes != self.saved_notes {
            match app.shared.storage.update_my_notes(id, &self.notes) {
                Ok(()) => self.saved_notes = self.notes.clone(),
                Err(_) => app.notice = Some(app.t("common-error-generic")),
            }
        }
    }
}

/// Draws the detail view. Returns `true` when the user went back to the list.
pub fn show(ui: &mut Ui, app: &mut CraftApp, st: &mut DetailState, id: MeetingId) -> bool {
    let t = theme::tokens(ui.ctx());
    st.load(app, id);
    let mut back = false;
    let (mut title_focus, mut notes_focus) = (false, false);

    ui.horizontal(|ui| {
        ui.set_min_height(CONTROL_HEIGHT);
        if ui
            .add(
                widgets::secondary_button(&t, &app.t("meetings-back"))
                    .icon(crate::icons::Icon::Back),
            )
            .clicked()
        {
            back = true;
        }
        let response = ui.add(
            TextEdit::singleline(&mut st.title)
                .id(Id::unique(("meeting-title", id.0)))
                .hint_text(app.t("meetings-title-hint"))
                .font(FontId::new(size::SECTION + 2.0, theme::serif()))
                .desired_width(f32::INFINITY)
                .min_size(egui::vec2(0.0, CONTROL_HEIGHT + space::S)),
        );
        title_focus = response.has_focus();
    });

    let Some(meeting) = st.meeting.clone() else {
        if st.missing {
            widgets::empty_state(ui, &t, &app.t("meetings-not-found"), None);
        }
        return back;
    };
    let live = app.state.meeting.clone().filter(|m| m.id == id);
    ui.label(widgets::muted(&t, meta_line(app, &meeting, live.is_some())));

    if let Some(live) = &live {
        live_card(ui, app, &t, live);
    }
    let tab = *st
        .tab
        .get_or_insert_with(|| MeetingTab::initial(&meeting, live.is_some()));
    ui.add_space(space::S);
    let labels: Vec<String> = MeetingTab::ALL
        .iter()
        .map(|x| app.t(x.label_key()))
        .collect();
    let current = MeetingTab::ALL.iter().position(|x| *x == tab).unwrap_or(0);
    if let Some(index) = widgets::segmented(ui, &t, &labels, current)
        && let Some(next) = MeetingTab::ALL.get(index)
    {
        st.tab = Some(*next);
        if *next == MeetingTab::Chat {
            st.focus_question = true;
        }
    }
    ui.add_space(space::M);
    match tab {
        MeetingTab::Transcript => {
            ScrollArea::vertical()
                .id_salt(("meeting-transcript", id.0))
                .auto_shrink([false, false])
                .stick_to_bottom(live.is_some())
                .show(ui, |ui| {
                    transcript_section(ui, app, &t, st, &meeting);
                    ui.add_space(space::L);
                });
        }
        MeetingTab::Summary => {
            ScrollArea::vertical()
                .id_salt(("meeting-summary", id.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    summary_section(ui, app, &t, st, &meeting, live.is_some());
                    ui.add_space(space::L);
                });
        }
        MeetingTab::Notes => {
            ui.label(widgets::small_muted(&t, app.t("meetings-notes-autosave")));
            ui.add_space(space::S);
            ScrollArea::vertical()
                .id_salt(("meeting-notes-scroll", id.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let rows = ((ui.available_height() - space::L) / 22.0).max(6.0) as usize;
                    let notes = ui.add(
                        TextEdit::multiline(&mut st.notes)
                            .id(Id::unique(("meeting-notes", id.0)))
                            .hint_text(app.t("meetings-notes-hint"))
                            .desired_width(f32::INFINITY)
                            .desired_rows(rows),
                    );
                    notes_focus = notes.has_focus();
                });
        }
        MeetingTab::Chat => chat_section(ui, app, &t, st, id),
    }
    st.save_edits(app, title_focus, notes_focus);
    back
}

/// Built-in questions of the Chat tab (i18n keys).
pub const DEFAULT_CHAT_SUGGESTIONS: [&str; 3] = [
    "meetings-chat-suggest-decisions",
    "meetings-chat-suggest-actions",
    "meetings-chat-suggest-missed",
];

/// Questions offered in the Chat tab: the user's own (Settings › Prompts › Questions), or the
/// built-in ones in the interface language.
pub fn chat_suggestions(app: &CraftApp) -> Vec<String> {
    match &app.settings.meetings.chat_suggestions {
        Some(list) => list
            .iter()
            .map(|q| q.trim().to_owned())
            .filter(|q| !q.is_empty())
            .collect(),
        None => DEFAULT_CHAT_SUGGESTIONS.iter().map(|k| app.t(k)).collect(),
    }
}

/// True while any AI task runs (one at a time).
fn ai_busy(app: &CraftApp) -> bool {
    matches!(
        &app.state.ai,
        Some(AiTask::Summarizing { .. } | AiTask::Merging { .. } | AiTask::Answering { .. })
    )
}

fn chat_section(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, st: &mut DetailState, id: MeetingId) {
    let busy = ai_busy(app);
    let answering = match &app.state.ai {
        Some(AiTask::Answering { meeting, partial }) if *meeting == id => Some(partial.clone()),
        _ => None,
    };
    let failure = match &app.state.ai {
        Some(AiTask::Failed { kind }) if st.chat_requested => Some(*kind),
        _ => None,
    };
    let input_height = CONTROL_HEIGHT + space::XL;
    let list_height = (ui.available_height() - input_height).max(120.0);
    let mut send: Option<String> = None;

    ScrollArea::vertical()
        .id_salt(("meeting-chat", id.0))
        .auto_shrink([false, false])
        .max_height(list_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if st.chat.is_empty() && answering.is_none() {
                widgets::empty_state(
                    ui,
                    t,
                    &app.t("meetings-chat-empty-title"),
                    Some(&app.t("meetings-chat-empty-body")),
                );
                ui.add_space(space::L);
                ui.vertical_centered(|ui| {
                    for text in chat_suggestions(app) {
                        if ui
                            .add_enabled(!busy, widgets::secondary_button(t, &text).small())
                            .clicked()
                        {
                            send = Some(text);
                        }
                        ui.add_space(space::XS);
                    }
                });
                return;
            }
            for message in &st.chat {
                if message.from_user {
                    user_bubble(ui, t, &message.text);
                } else {
                    let copy_id = -(CHAT_COPY_BASE + message.id);
                    let label = if app.is_copied(ui.ctx(), copy_id) {
                        app.t("common-copied")
                    } else {
                        app.t("meetings-chat-copy")
                    };
                    let copy = answer_bubble(ui, t, &message.text, Some(&label));
                    if copy {
                        app.copy_text(ui.ctx(), copy_id, &message.text);
                    }
                }
                ui.add_space(space::S);
            }
            if let Some(partial) = &answering {
                if partial.is_empty() {
                    ui.horizontal(|ui| {
                        widgets::pulse_dot(ui, t);
                        ui.label(widgets::muted(t, app.t("meetings-chat-thinking")));
                    });
                } else {
                    answer_bubble(ui, t, partial, None);
                }
            }
            if let Some(kind) = failure {
                ui.label(widgets::error_text(t, ai_failure_text(app, kind)));
            }
            ui.add_space(space::S);
        });

    ui.add_space(space::S);
    ui.horizontal(|ui| {
        ui.set_min_height(CONTROL_HEIGHT);
        // Room for the Send button, and for "Clear" once there is a conversation.
        let right = if st.chat.is_empty() { 120.0 } else { 330.0 };
        let input = ui.add(
            TextEdit::singleline(&mut st.question)
                .id(Id::unique(("meeting-question", id.0)))
                .hint_text(app.t("meetings-chat-hint"))
                .desired_width((ui.available_width() - right).max(160.0))
                .min_size(vec2(0.0, CONTROL_HEIGHT))
                .margin(Margin::symmetric(space::M as i8, space::M as i8)),
        );
        if std::mem::take(&mut st.focus_question) {
            input.request_focus();
        }
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let can_send = !busy && !st.question.trim().is_empty();
        if answering.is_some() {
            if ui
                .add(
                    widgets::secondary_button(t, &app.t("meetings-chat-stop"))
                        .icon(crate::icons::Icon::Stop),
                )
                .clicked()
            {
                app.send(Command::CancelAi);
            }
        } else if ui
            .add_enabled(
                can_send,
                widgets::primary_button(t, &app.t("meetings-chat-send"))
                    .icon(crate::icons::Icon::Send),
            )
            .clicked()
            || (enter && can_send)
        {
            send = Some(std::mem::take(&mut st.question));
            st.focus_question = true;
        }
        if !st.chat.is_empty()
            && ui
                .add_enabled(
                    !busy,
                    widgets::ghost_button(t, &app.t("meetings-chat-clear"))
                        .icon(crate::icons::Icon::Trash),
                )
                .clicked()
        {
            st.confirm_clear_chat = true;
        }
    });

    if let Some(question) = send.filter(|q| !q.trim().is_empty()) {
        st.chat_requested = true;
        st.summary_requested = false;
        app.send(Command::AskMeeting {
            meeting: id,
            question,
        });
    }

    if st.confirm_clear_chat {
        let text = widgets::ConfirmText {
            title: &app.t("meetings-chat-clear-title"),
            body: &app.t("meetings-chat-clear-body"),
            confirm: &app.t("meetings-chat-clear"),
            cancel: &app.t("common-cancel"),
        };
        if let Some(confirmed) =
            widgets::confirm_modal(ui.ctx(), t, Id::unique(("meeting-chat-clear", id.0)), &text)
        {
            st.confirm_clear_chat = false;
            if confirmed {
                app.send(Command::ClearMeetingChat(id));
            }
        }
    }
}

/// The user's question: a lilac bubble on the right.
fn user_bubble(ui: &mut Ui, t: &Tokens, text: &str) {
    let max = ui.available_width() * 0.75;
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        egui::Frame::new()
            .fill(t.lilac)
            .corner_radius(18)
            .inner_margin(Margin::symmetric(space::L as i8, space::M as i8))
            .show(ui, |ui| {
                ui.set_max_width(max);
                ui.label(RichText::new(text.trim()).size(size::BODY).color(t.ink));
            });
    });
}

/// An AI answer: a card with the rendered Markdown. Returns true when "Copy" was clicked.
fn answer_bubble(ui: &mut Ui, t: &Tokens, text: &str, copy_label: Option<&str>) -> bool {
    let mut copy = false;
    let max = ui.available_width() * 0.9;
    widgets::card_frame(t, t.surface).show(ui, |ui| {
        ui.set_max_width(max);
        ui.vertical(|ui| {
            markdown::show(ui, t, text);
            if let Some(label) = copy_label {
                ui.add_space(space::XS);
                copy = ui
                    .add(
                        widgets::ghost_button(t, label)
                            .small()
                            .icon(crate::icons::Icon::Copy),
                    )
                    .clicked();
            }
        });
    });
    copy
}

fn live_card(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, live: &cv_domain::app::LiveMeeting) {
    widgets::section_header(ui, t, &app.t("meetings-live-title"));
    widgets::card(ui, t, |ui| {
        let secs = elapsed_secs(live.started_at_ms, export::now_unix_ms());
        ui.horizontal(|ui| {
            widgets::pulse_dot(ui, t);
            ui.label(
                RichText::new(format_clock(secs))
                    .font(FontId::new(size::DISPLAY + 8.0, theme::serif()))
                    .color(t.danger_text),
            );
        });
        let mic = if live.mic_muted {
            app.t("meetings-live-mic-off")
        } else {
            app.t("meetings-live-mic-on")
        };
        ui.label(mic);
        let system = if live.capturing_system_audio {
            app.t("meetings-live-system-on")
        } else {
            app.t("meetings-live-system-off")
        };
        ui.label(system);
        ui.label(widgets::muted(
            t,
            app.t_args(
                "meetings-live-pending",
                &[("count", num(live.pending_segments as u64))],
            ),
        ));
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            let toggle = if live.mic_muted {
                app.t("meetings-live-unmute")
            } else {
                app.t("meetings-live-mute")
            };
            let mic_icon = if live.mic_muted {
                crate::icons::Icon::Mic
            } else {
                crate::icons::Icon::MicOff
            };
            if ui
                .add(widgets::secondary_button(t, &toggle).icon(mic_icon))
                .clicked()
            {
                app.send(Command::SetMeetingMicMuted(!live.mic_muted));
            }
            if ui
                .add(
                    widgets::danger_button(t, &app.t("meetings-live-stop"))
                        .icon(crate::icons::Icon::Stop),
                )
                .clicked()
            {
                app.send(Command::StopMeeting);
            }
        });
        ui.add_space(space::XS);
        ui.label(widgets::small_muted(t, app.t("meetings-live-note")));
    });
}

fn summary_section(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    st: &mut DetailState,
    meeting: &Meeting,
    is_live: bool,
) {
    let id = meeting.id;
    let summarizing_here = matches!(&app.state.ai,
        Some(AiTask::Summarizing { meeting: m, .. }) if *m == id);
    let busy = ai_busy(app);
    let ready = !is_live && meeting.status == MeetingStatus::Done;
    let summary = meeting
        .summary
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned);
    ui.horizontal_wrapped(|ui| {
        let options: Vec<(Option<PromptId>, String)> = st
            .prompts
            .iter()
            .map(|p| (Some(p.id), prompt_option_label(app, p)))
            .collect();
        if let Some(chosen) = widgets::dropdown(
            ui,
            ("summary-prompt", id.0),
            &app.t("meetings-summary-prompt"),
            &st.prompt,
            &options,
        ) {
            st.prompt = chosen;
        }
        let label = if meeting.summary.is_some() {
            app.t("meetings-summary-regenerate")
        } else {
            app.t("meetings-summary-generate")
        };
        if ui
            .add_enabled(
                ready && !busy,
                widgets::primary_button(t, &label).icon(crate::icons::Icon::Sparkles),
            )
            .clicked()
        {
            st.summary_requested = true;
            st.chat_requested = false;
            app.send(Command::Summarize {
                meeting: id,
                prompt: st.prompt,
            });
        }
        if summarizing_here
            && ui
                .add(widgets::secondary_button(
                    t,
                    &app.t("meetings-summary-cancel"),
                ))
                .clicked()
        {
            app.send(Command::CancelAi);
        }
        if let Some(summary) = summary.as_deref().filter(|_| !summarizing_here) {
            let label = if app.is_copied(ui.ctx(), COPY_SUMMARY) {
                app.t("common-copied")
            } else {
                app.t("meetings-summary-copy")
            };
            if ui
                .add(widgets::secondary_button(t, &label).icon(crate::icons::Icon::Copy))
                .clicked()
            {
                app.copy_text(ui.ctx(), COPY_SUMMARY, summary);
            }
        }
    });
    if !ready {
        ui.label(widgets::small_muted(t, app.t("meetings-summary-after-end")));
    }
    match &app.state.ai {
        Some(AiTask::Summarizing {
            meeting: m,
            partial,
        }) if *m == id => {
            if partial.is_empty() {
                ui.label(widgets::muted(t, app.t("meetings-summary-running")));
            } else {
                let partial = partial.clone();
                widgets::card(ui, t, |ui| markdown::show(ui, t, &partial));
            }
            return;
        }
        Some(AiTask::Failed { kind }) if st.summary_requested => {
            ui.label(widgets::error_text(t, ai_failure_text(app, *kind)));
        }
        _ => {}
    }
    match summary.as_deref() {
        Some(summary) => {
            widgets::card(ui, t, |ui| markdown::show(ui, t, summary));
        }
        None => {
            ui.label(widgets::muted(t, app.t("meetings-summary-none")));
        }
    }
}

fn transcript_section(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    st: &DetailState,
    meeting: &Meeting,
) {
    let me = app.me_label();
    let them = app.t("meeting-speaker-them");
    let labels = ExportLabels {
        summary: &app.t("meetings-summary"),
        my_notes: &app.t("meetings-my-notes"),
        transcript: &app.t("meetings-transcript"),
        me: &me,
        them: &them,
    };
    ui.horizontal(|ui| {
        let md_label = if app.is_copied(ui.ctx(), COPY_MARKDOWN) {
            app.t("common-copied")
        } else {
            app.t("meetings-copy-markdown")
        };
        if ui
            .add(widgets::secondary_button(t, &md_label).icon(crate::icons::Icon::Copy))
            .clicked()
        {
            let date = format_local(meeting.started_at_ms, &app.t("datetime-format"));
            let mut shown = meeting.clone();
            shown.title = display_title(app, meeting);
            shown.my_notes = st.notes.clone();
            let text = export::markdown(&shown, &date, &st.segments, &labels);
            app.copy_text(ui.ctx(), COPY_MARKDOWN, &text);
        }
        let tr_label = if app.is_copied(ui.ctx(), COPY_TRANSCRIPT) {
            app.t("common-copied")
        } else {
            app.t("meetings-copy-transcript")
        };
        if ui
            .add_enabled(
                !st.segments.is_empty(),
                widgets::secondary_button(t, &tr_label).icon(crate::icons::Icon::Copy),
            )
            .clicked()
        {
            let text = export::transcript_text(&st.segments, &labels);
            app.copy_text(ui.ctx(), COPY_TRANSCRIPT, &text);
        }
    });
    if st.segments.is_empty() {
        ui.label(widgets::muted(t, app.t("meetings-transcript-empty")));
        return;
    }
    ui.add_space(space::XS);
    for segment in &st.segments {
        let (name, color) = match segment.source {
            SegmentSource::Me => (&me, t.violet),
            SegmentSource::Them => (&them, t.muted),
        };
        let clock = format_clock(u64::try_from(segment.start_ms).unwrap_or(0) / 1000);
        let body = |color| TextFormat {
            font_id: FontId::new(size::BODY, egui::FontFamily::Proportional),
            color,
            ..Default::default()
        };
        let mut job = LayoutJob::default();
        job.append(&format!("{clock}  "), 0.0, body(t.muted));
        job.append(
            &format!("{name}  "),
            0.0,
            TextFormat {
                font_id: FontId::new(size::BODY, theme::semibold()),
                ..body(color)
            },
        );
        job.append(segment.text.trim(), 0.0, body(t.ink));
        ui.add(egui::Label::new(job));
        ui.add_space(space::XS);
    }
}
