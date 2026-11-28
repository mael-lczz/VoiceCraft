//! Meeting detail: title, notes, summary, transcript and the live recording controls.

use cv_domain::app::{AiTask, Command};
use cv_domain::{MeetingId, PromptId};
use cv_storage::{Meeting, MeetingStatus, Prompt, PromptKind, Segment, SegmentSource};
use egui::text::{LayoutJob, TextFormat};
use egui::{FontId, Id, RichText, ScrollArea, TextEdit, Ui};

use super::export::{self, ExportLabels, elapsed_secs, format_clock};
use super::{display_title, meta_line};
use crate::app::CraftApp;
use crate::format::{format_local, num};
use crate::theme::{self, CONTROL_HEIGHT, Tokens, size, space};
use crate::views::ai_failure_text;
use crate::views::settings::prompt_option_label;
use crate::widgets;

/// Ids for the "Copied" feedback of the two copy buttons (history rows use positive ids).
const COPY_MARKDOWN: i64 = -1;
const COPY_TRANSCRIPT: i64 = -2;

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
            .add(widgets::secondary_button(&t, &app.t("meetings-back")))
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

    ScrollArea::vertical()
        .id_salt(("meeting-detail", id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if let Some(live) = &live {
                live_card(ui, app, &t, live);
            }
            widgets::section_header(ui, &t, &app.t("meetings-my-notes"));
            let notes = ui.add(
                TextEdit::multiline(&mut st.notes)
                    .id(Id::unique(("meeting-notes", id.0)))
                    .hint_text(app.t("meetings-notes-hint"))
                    .desired_width(f32::INFINITY)
                    .desired_rows(5),
            );
            notes_focus = notes.has_focus();

            summary_section(ui, app, &t, st, &meeting, live.is_some());
            transcript_section(ui, app, &t, st, &meeting);
            ui.add_space(space::L);
        });
    st.save_edits(app, title_focus, notes_focus);
    back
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
            if ui.add(widgets::secondary_button(t, &toggle)).clicked() {
                app.send(Command::SetMeetingMicMuted(!live.mic_muted));
            }
            if ui
                .add(widgets::danger_button(t, &app.t("meetings-live-stop")))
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
    widgets::section_header(ui, t, &app.t("meetings-summary"));
    let summarizing_here = matches!(&app.state.ai,
        Some(AiTask::Summarizing { meeting: m, .. }) if *m == id);
    let busy = matches!(
        &app.state.ai,
        Some(AiTask::Summarizing { .. } | AiTask::Merging { .. })
    );
    let ready = !is_live && meeting.status == MeetingStatus::Done;
    ui.horizontal(|ui| {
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
            .add_enabled(ready && !busy, widgets::primary_button(t, &label))
            .clicked()
        {
            st.summary_requested = true;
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
                ui.label(partial);
            }
            return;
        }
        Some(AiTask::Failed { kind }) if st.summary_requested => {
            ui.label(widgets::error_text(t, ai_failure_text(app, *kind)));
        }
        _ => {}
    }
    match meeting.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(summary) => {
            widgets::card(ui, t, |ui| {
                ui.label(summary);
            });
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
    widgets::section_header(ui, t, &app.t("meetings-transcript"));
    let me = app.t("meeting-speaker-me");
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
        if ui.add(widgets::secondary_button(t, &md_label)).clicked() {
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
                widgets::secondary_button(t, &tr_label),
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
