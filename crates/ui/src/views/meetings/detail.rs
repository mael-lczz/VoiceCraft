//! Meeting detail: title, the live recording controls, then four tabs — transcript, summary,
//! my notes and chat (questions about the meeting, answered by the AI provider).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cv_domain::app::{AiTask, Command};
use cv_domain::{MeetingId, PromptId, SegmentId};
use cv_storage::{ChatMessage, Meeting, MeetingStatus, Prompt, PromptKind, Segment, SegmentSource};
use egui::text::{LayoutJob, TextFormat};
use egui::{FontId, Id, RichText, ScrollArea, TextEdit, Ui};

use super::export::{self, ExportLabels, format_clock};
use super::pdf::{PdfPart, file_name_ext, meeting_pdf};
use super::{audio, chat, display_title, meta_line};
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
    /// Moments marked important.
    marks: Vec<cv_storage::Mark>,
    /// Folders the meeting can be put in.
    folders: Vec<cv_storage::Folder>,
    /// Names the user gave to speakers (speaker number → name).
    speaker_names: HashMap<u32, String>,
    /// Speaker being renamed and the text typed so far.
    renaming: Option<(u32, String)>,
    missing: bool,
    title: String,
    saved_title: String,
    prompts: Vec<Prompt>,
    prompt: Option<PromptId>,
    loaded_key: Option<(u64, bool)>,
    /// A summary was asked from this view, so a failure belongs to it.
    summary_requested: bool,
    tab: Option<MeetingTab>,
    chat: Vec<ChatMessage>,
    chat_box: chat::ChatBox,
    /// The recording of this meeting (path, bytes), looked up at most every few seconds.
    audio: Option<(PathBuf, u64)>,
    audio_checked: Option<Instant>,
    confirm_delete_audio: bool,
    confirm_retranscribe: bool,
    /// The transcript line being corrected.
    editing: Option<LineEdit>,
    /// A corrected word offered to the vocabulary: (what was heard, what it should be).
    vocab_offer: Option<(String, String)>,
    /// Development snapshot tour: open the correction of a line on the next frame.
    tour_edit: bool,
    /// Development snapshot tour: tab to show once the meeting asked for is loaded.
    tour_tab: Option<MeetingTab>,
}

/// Who said a line, as chosen when correcting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Me,
    /// One of the identified participants (0-based).
    Person(u32),
    /// The others, not told apart.
    Unknown,
}

/// A transcript line being corrected.
struct LineEdit {
    id: SegmentId,
    text: String,
    original: String,
    who: Who,
    /// Source of the lines that are not "Me" in this meeting (live: Them, file: File).
    other: SegmentSource,
}

impl DetailState {
    fn load(&mut self, app: &mut CraftApp, id: MeetingId) {
        if self.id != Some(id) {
            let tour_tab = self.tour_tab.take();
            *self = Self {
                id: Some(id),
                tab: tour_tab,
                ..Self::default()
            };
        }
        let done_here = matches!(&app.state.ai, Some(AiTask::Done { meeting }) if *meeting == id);
        let key = (app.state.data_version, done_here);
        if self.loaded_key == Some(key) {
            return;
        }
        self.loaded_key = Some(key);
        self.audio_checked = None;
        let storage = &app.shared.storage;
        match storage.get_meeting(id) {
            Ok(meeting) => {
                self.missing = false;
                // Keep what the user is typing: only follow the stored text when unedited.
                if self.title == self.saved_title {
                    self.title = meeting.title.clone();
                }
                self.saved_title = meeting.title.clone();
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
        self.marks = storage.list_marks(id).unwrap_or_default();
        self.folders = storage.list_folders().unwrap_or_default();
        if let Ok(names) = storage.speaker_names(id) {
            self.speaker_names = names;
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

    /// Looks for the recording again when the data changed or the last look is a few seconds old.
    fn refresh_audio(&mut self, app: &CraftApp, id: MeetingId) {
        let stale = self
            .audio_checked
            .is_none_or(|at| at.elapsed() > Duration::from_secs(3));
        if !stale {
            return;
        }
        self.audio = cv_storage::audio::audio_file(&app.shared.paths, id).map(|path| {
            let size = std::fs::metadata(&path).map_or(0, |m| m.len());
            (path, size)
        });
        self.audio_checked = Some(Instant::now());
    }

    /// Shows `id` on `tab` the next time it is drawn.
    pub fn request_tab(&mut self, id: MeetingId, tab: MeetingTab) {
        if self.id != Some(id) {
            *self = Self {
                id: Some(id),
                ..Self::default()
            };
        }
        self.tab = Some(tab);
    }

    /// Shows a given tab (development snapshot tour).
    pub fn tour_tab(&mut self, tab: MeetingTab) {
        self.tab = Some(tab);
        self.tour_tab = Some(tab);
    }

    /// Corrects the second line and offers a word to the vocabulary (development snapshot tour).
    pub fn tour_line_edit(&mut self) {
        self.tour_edit = true;
    }

    /// Saves the title once the user left the field.
    fn save_edits(&mut self, app: &mut CraftApp, title_focus: bool) {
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
    }
}

/// Draws the detail view. Returns `true` when the user went back to the list.
pub fn show(ui: &mut Ui, app: &mut CraftApp, st: &mut DetailState, id: MeetingId) -> bool {
    let t = theme::tokens(ui.ctx());
    st.load(app, id);
    st.refresh_audio(app, id);
    if app.state.retranscription_failed == Some(id) {
        app.notice = Some(app.t("meetings-retranscribe-failed"));
        app.state.retranscription_failed = None;
        app.shared.state.update(|s| s.retranscription_failed = None);
    }
    let mut back = false;
    let mut title_focus = false;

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
    ui.horizontal_wrapped(|ui| {
        ui.label(widgets::muted(&t, meta_line(app, &meeting, live.is_some())));
        folder_choice(ui, app, st, &meeting);
    });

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
            st.chat_box.focus = true;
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
                    audio_card(ui, app, &t, st, &meeting, live.is_some());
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
            crate::notes::editor(ui, app, &t, id, "main");
        }
        MeetingTab::Chat => chat_section(ui, app, &t, st, id),
    }
    st.save_edits(app, title_focus);
    back
}

/// True while any AI task runs (one at a time).
pub fn ai_busy(app: &CraftApp) -> bool {
    matches!(
        &app.state.ai,
        Some(
            AiTask::Summarizing { .. }
                | AiTask::Merging { .. }
                | AiTask::Answering { .. }
                | AiTask::AnsweringAll { .. }
        )
    )
}

fn chat_section(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, st: &mut DetailState, id: MeetingId) {
    let answering = match &app.state.ai {
        Some(AiTask::Answering { meeting, partial }) if *meeting == id => Some(partial.clone()),
        _ => None,
    };
    let data = chat::ChatData {
        scope: id.0,
        messages: &st.chat,
        answering,
        empty_body: app.t("meetings-chat-empty-body"),
        clear_body: app.t("meetings-chat-clear-body"),
        hint: app.t("meetings-chat-hint"),
        compact: false,
    };
    match chat::show(ui, app, t, &mut st.chat_box, &data) {
        Some(chat::ChatEvent::Send(question)) => {
            st.summary_requested = false;
            app.send(Command::AskMeeting {
                meeting: id,
                question,
            });
        }
        Some(chat::ChatEvent::Clear) => app.send(Command::ClearMeetingChat(id)),
        None => {}
    }
}

fn live_card(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, live: &cv_domain::app::LiveMeeting) {
    widgets::section_header(ui, t, &app.t("meetings-live-title"));
    widgets::card(ui, t, |ui| {
        let secs = live.elapsed_ms(export::now_unix_ms()) / 1000;
        let paused = live.is_paused();
        ui.horizontal(|ui| {
            if !paused {
                widgets::pulse_dot(ui, t);
            }
            ui.label(
                RichText::new(format_clock(secs))
                    .font(FontId::new(size::DISPLAY + 8.0, theme::serif()))
                    .color(if paused { t.muted } else { t.danger_text }),
            );
            if paused {
                widgets::tag(ui, t, &app.t("meetings-live-paused"), widgets::TagKind::Sun);
            }
        });
        if paused {
            ui.add(egui::Label::new(app.t("meetings-live-paused-note")).wrap());
        }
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
                .add_enabled(
                    !paused,
                    widgets::secondary_button(t, &toggle).icon(mic_icon),
                )
                .clicked()
            {
                app.send(Command::SetMeetingMicMuted(!live.mic_muted));
            }
            let (pause_label, pause_icon) = if paused {
                (app.t("meetings-live-resume"), crate::icons::Icon::Play)
            } else {
                (app.t("meetings-live-pause"), crate::icons::Icon::Pause)
            };
            if ui
                .add(widgets::secondary_button(t, &pause_label).icon(pause_icon))
                .clicked()
            {
                app.send(Command::SetMeetingPaused(!paused));
            }
            if ui
                .add_enabled(
                    !paused,
                    widgets::secondary_button(t, &app.t("meetings-mark")),
                )
                .on_hover_text(app.t("meetings-mark-hint"))
                .clicked()
            {
                app.send(Command::MarkMoment);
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

/// Card above the transcript: the recording of the meeting, with Listen, Show in Finder,
/// Export and Delete (the transcript and summary stay).
fn audio_card(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    st: &mut DetailState,
    meeting: &Meeting,
    is_live: bool,
) {
    let Some((path, size)) = st.audio.clone() else {
        return;
    };
    let mut parts = vec![app.t("meetings-audio-label"), audio::format_size(app, size)];
    if let Some(secs) = export::duration_secs(meeting) {
        parts.push(format_clock(secs));
    }
    let title = display_title(app, meeting);
    let mut deleted = false;
    widgets::card(ui, t, |ui| {
        ui.label(
            RichText::new(parts.join(" · "))
                .family(theme::semibold())
                .color(t.ink),
        );
        ui.add_space(space::XS);
        if is_live {
            ui.label(widgets::small_muted(t, app.t("meetings-audio-in-progress")));
            return;
        }
        let redoing = app
            .state
            .retranscription
            .clone()
            .filter(|r| r.meeting == meeting.id);
        if let Some(job) = redoing {
            let key = if job.recovering {
                "meetings-recovering"
            } else {
                "meetings-retranscribing"
            };
            let percent = (job.progress * 100.0).round() as u64;
            ui.label(widgets::small_muted(
                t,
                app.t_args(key, &[("percent", num(percent))]),
            ));
            ui.add_space(space::XS);
            widgets::progress_bar(ui, t, job.progress);
            return;
        }
        let listening = crate::player::is_open(app, &path);
        if listening {
            crate::player::bar(ui, app, t, &path);
            ui.add_space(space::S);
        }
        ui.horizontal_wrapped(|ui| {
            if !listening
                && ui
                    .add(
                        widgets::secondary_button(t, &app.t("meetings-audio-listen"))
                            .icon(crate::icons::Icon::Play),
                    )
                    .clicked()
            {
                crate::player::listen(app, &path);
            }
            if ui
                .add(
                    widgets::secondary_button(t, &app.t("meetings-audio-reveal"))
                        .icon(crate::icons::Icon::Window),
                )
                .clicked()
            {
                cv_platform_macos::shell::reveal_in_finder(&path);
            }
            if ui
                .add(
                    widgets::secondary_button(t, &app.t("meetings-audio-export"))
                        .icon(crate::icons::Icon::Download),
                )
                .clicked()
                && let Some(ok) = audio::export_to_chosen_path(
                    &title,
                    &path,
                    &app.t("meetings-audio-export-title"),
                )
            {
                app.notice = Some(app.t(if ok {
                    "meetings-export-done"
                } else {
                    "meetings-export-failed"
                }));
            }
            let free = app.state.retranscription.is_none();
            if ui
                .add_enabled(
                    free,
                    widgets::secondary_button(t, &app.t("meetings-retranscribe"))
                        .icon(crate::icons::Icon::Refresh),
                )
                .on_hover_text(app.t("meetings-retranscribe-hint"))
                .clicked()
            {
                st.confirm_retranscribe = true;
            }
            if ui
                .add(
                    widgets::danger_button(t, &app.t("meetings-audio-delete"))
                        .icon(crate::icons::Icon::Trash),
                )
                .clicked()
            {
                st.confirm_delete_audio = true;
            }
        });
    });
    if st.confirm_retranscribe {
        let text = widgets::ConfirmText {
            title: &app.t("meetings-retranscribe-title"),
            body: &app.t("meetings-retranscribe-body"),
            confirm: &app.t("meetings-retranscribe-confirm"),
            cancel: &app.t("common-cancel"),
        };
        if let Some(confirmed) = widgets::confirm_modal(
            ui.ctx(),
            t,
            Id::unique(("meeting-retranscribe", meeting.id.0)),
            &text,
        ) {
            st.confirm_retranscribe = false;
            if confirmed {
                st.editing = None;
                st.vocab_offer = None;
                app.send(Command::RetranscribeMeeting(meeting.id));
            }
        }
    }
    ui.add_space(space::S);
    if st.confirm_delete_audio {
        let text = widgets::ConfirmText {
            title: &app.t("meetings-audio-delete-title"),
            body: &app.t("meetings-audio-delete-body"),
            confirm: &app.t("common-delete"),
            cancel: &app.t("common-cancel"),
        };
        if let Some(confirmed) = widgets::confirm_modal(
            ui.ctx(),
            t,
            Id::unique(("meeting-audio-delete", meeting.id.0)),
            &text,
        ) {
            st.confirm_delete_audio = false;
            deleted = confirmed;
        }
    }
    if deleted {
        crate::player::stop(app, &path);
        cv_storage::audio::delete_audio(&app.shared.paths, meeting.id);
        st.audio = None;
        st.audio_checked = None;
    }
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
            st.chat_box.requested = false;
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
            if ui
                .add(
                    widgets::secondary_button(t, &app.t("meetings-export-md"))
                        .icon(crate::icons::Icon::Download),
                )
                .clicked()
            {
                let date = format_local(meeting.started_at_ms, &app.t("datetime-format"));
                let mut shown = meeting.clone();
                shown.title = display_title(app, meeting);
                let (summary_label, notes_label, transcript_label) = (
                    app.t("meetings-summary"),
                    app.t("meetings-my-notes"),
                    app.t("meetings-transcript"),
                );
                let labels = ExportLabels {
                    summary: &summary_label,
                    my_notes: &notes_label,
                    transcript: &transcript_label,
                    me: "",
                    them: "",
                    file: "",
                    speakers: &[],
                };
                let text = export::summary_markdown(&shown, &date, &labels);
                let name = export::file_name(&shown.title, &summary_label);
                save_markdown(app, &name, &text);
            }
            if ui
                .add(
                    widgets::secondary_button(t, &app.t("meetings-export-pdf"))
                        .icon(crate::icons::Icon::Download),
                )
                .clicked()
            {
                save_pdf(app, meeting, &st.segments, PdfPart::Summary);
            }
            if ui
                .add(
                    widgets::ghost_button(t, &app.t("meetings-export-pdf-all"))
                        .icon(crate::icons::Icon::Download),
                )
                .clicked()
            {
                save_pdf(app, meeting, &st.segments, PdfPart::All);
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
        Some(AiTask::Failed { kind })
            if st.summary_requested && meeting.summary_error.is_none() =>
        {
            ui.label(widgets::error_text(t, ai_failure_text(app, *kind)));
        }
        _ => {}
    }
    match summary.as_deref() {
        Some(summary) => {
            widgets::card(ui, t, |ui| markdown::show(ui, t, summary));
        }
        None if meeting.summary_error.is_some() => {
            let kind = cv_domain::app::FailureKind::from_ai_key(
                meeting.summary_error.as_deref().unwrap_or(""),
            );
            let mut retry = false;
            widgets::card_filled(ui, t, t.sun, |ui| {
                ui.label(
                    RichText::new(app.t("meetings-summary-failed"))
                        .family(theme::semibold())
                        .color(t.ink),
                );
                ui.add(
                    egui::Label::new(RichText::new(ai_failure_text(app, kind)).color(t.ink)).wrap(),
                );
                ui.add_space(space::XS);
                retry = ui
                    .add_enabled(
                        ready && !busy,
                        widgets::primary_button(t, &app.t("meetings-summary-retry"))
                            .icon(crate::icons::Icon::Refresh),
                    )
                    .clicked();
            });
            if retry {
                st.summary_requested = true;
                st.chat_box.requested = false;
                app.send(Command::Summarize {
                    meeting: id,
                    prompt: st.prompt,
                });
            }
        }
        None => {
            ui.label(widgets::muted(t, app.t("meetings-summary-none")));
            if ready && !busy {
                ui.add_space(space::S);
                let asked = crate::views::auto_summary_question(ui, app, t, Some((id, st.prompt)));
                st.summary_requested |= asked;
            }
        }
    }
}

/// Folder of the meeting, changed from a dropdown (only once folders exist).
fn folder_choice(ui: &mut Ui, app: &mut CraftApp, st: &DetailState, meeting: &Meeting) {
    if st.folders.is_empty() {
        return;
    }
    let mut options = vec![(None, app.t("meetings-folder-none"))];
    options.extend(st.folders.iter().map(|f| (Some(f.id), f.name.clone())));
    let label = app.t("meetings-folder-label");
    ui.label(widgets::muted(
        &theme::tokens(ui.ctx()),
        format!("· {label}"),
    ));
    ui.spacing_mut().combo_width = 180.0;
    if let Some(folder) = widgets::dropdown(
        ui,
        ("meeting-folder", meeting.id.0),
        &label,
        &meeting.folder,
        &options,
    ) {
        match app.shared.storage.move_to_folder(&[meeting.id], folder) {
            Ok(()) => app.data_changed(),
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
    }
}

/// "★ Important moment · 12:34" between the lines, with a button to remove it.
fn mark_row(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, mark: &cv_storage::Mark) {
    let clock = format_clock(u64::try_from(mark.at_ms).unwrap_or(0) / 1000);
    ui.horizontal(|ui| {
        widgets::tag(
            ui,
            t,
            &app.t_args("meetings-mark-row", &[("time", clock.into())]),
            widgets::TagKind::Lilac,
        );
        if ui
            .add(widgets::ghost_button(t, &app.t("meetings-mark-remove")).small())
            .clicked()
        {
            app.send(Command::DeleteMark(mark.id));
        }
    });
}

/// "Speakers" row above the transcript: one pill per identified speaker; clicking one lets
/// the user rename it.
fn speakers_row(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    st: &mut DetailState,
    labels: &[String],
) {
    if labels.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(widgets::small_muted(t, app.t("meeting-speakers-title")));
        for (n, label) in (0u32..).zip(labels) {
            if ui.add(widgets::secondary_button(t, label)).clicked() {
                let current = st.speaker_names.get(&n).cloned().unwrap_or_default();
                st.renaming = Some((n, current));
            }
        }
    });
    let Some((n, text)) = st.renaming.as_mut() else {
        ui.add_space(space::S);
        return;
    };
    let n = *n;
    let (mut save, mut cancel) = (false, false);
    ui.horizontal(|ui| {
        let edit = ui.add(
            TextEdit::singleline(text)
                .id(Id::unique(("speaker-name", n)))
                .hint_text(app.t("meeting-speaker-name-hint"))
                .desired_width(220.0),
        );
        if !edit.has_focus() && !edit.lost_focus() {
            edit.request_focus();
        }
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
        save = ui
            .add(widgets::primary_button(t, &app.t("meeting-speaker-save")))
            .clicked()
            || enter;
    });
    if save {
        let name = text.trim().to_owned();
        if let Some(id) = st.id
            && app.shared.storage.set_speaker_name(id, n, &name).is_ok()
        {
            if name.is_empty() {
                st.speaker_names.remove(&n);
            } else {
                st.speaker_names.insert(n, name);
            }
            app.data_changed();
        } else {
            app.notice = Some(app.t("common-error-generic"));
        }
        st.renaming = None;
    } else if cancel {
        st.renaming = None;
    }
    ui.add_space(space::S);
}

fn transcript_section(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    st: &mut DetailState,
    meeting: &Meeting,
) {
    let me = app.me_label();
    let speakers =
        crate::format::speaker_labels(&st.segments, &st.speaker_names, |n| app.person_label(n));
    let them = app.t("meeting-speaker-them");
    let file = app.t("meeting-speaker-file");
    let labels = ExportLabels {
        summary: &app.t("meetings-summary"),
        my_notes: &app.t("meetings-my-notes"),
        transcript: &app.t("meetings-transcript"),
        me: &me,
        them: &them,
        file: &file,
        speakers: &speakers,
    };
    ui.horizontal_wrapped(|ui| {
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
            shown.my_notes = app.notes_text(meeting.id);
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
        if ui
            .add_enabled(
                !st.segments.is_empty(),
                widgets::secondary_button(t, &app.t("meetings-export-md"))
                    .icon(crate::icons::Icon::Download),
            )
            .clicked()
        {
            let date = format_local(meeting.started_at_ms, &app.t("datetime-format"));
            let mut shown = meeting.clone();
            shown.title = display_title(app, meeting);
            let text = export::transcript_markdown(&shown, &date, &st.segments, &labels);
            let name = export::file_name(&shown.title, &app.t("meetings-transcript"));
            save_markdown(app, &name, &text);
        }
        if ui
            .add_enabled(
                !st.segments.is_empty(),
                widgets::secondary_button(t, &app.t("meetings-export-pdf"))
                    .icon(crate::icons::Icon::Download),
            )
            .clicked()
        {
            save_pdf(app, meeting, &st.segments, PdfPart::Transcript);
        }
    });
    if st.segments.is_empty() {
        ui.label(widgets::muted(t, app.t("meetings-transcript-empty")));
        return;
    }
    ui.add_space(space::XS);
    speakers_row(ui, app, t, st, &speakers);
    vocab_offer(ui, app, t, st);
    let live = app
        .state
        .meeting
        .as_ref()
        .is_some_and(|m| m.id == meeting.id);
    let redoing = app
        .state
        .retranscription
        .as_ref()
        .is_some_and(|r| r.meeting == meeting.id);
    // Clicking the time of a line plays the recording from there (not while recording).
    let audio = st
        .audio
        .as_ref()
        .filter(|_| !live && !redoing)
        .map(|(p, _)| p.clone());
    let playing_ms = audio
        .as_ref()
        .and_then(|p| crate::player::position(app, p))
        .map(|secs| (secs * 1000.0) as i64);
    let can_edit = !live && !redoing;
    if !can_edit {
        st.editing = None;
    }
    let (listen_label, edit_label) = (app.t("meetings-line-listen"), app.t("meetings-line-edit"));
    let mut listen_from: Option<f64> = None;
    let mut start_edit: Option<SegmentId> = None;
    let touring = std::mem::take(&mut st.tour_edit);
    if touring {
        start_edit = st.segments.get(1).map(|s| s.id);
    }
    let segments = std::mem::take(&mut st.segments);
    let marks = st.marks.clone();
    let mut next_mark = 0;
    for segment in &segments {
        while let Some(mark) = marks.get(next_mark).filter(|m| m.at_ms <= segment.start_ms) {
            mark_row(ui, app, t, mark);
            next_mark += 1;
        }
        if st.editing.as_ref().is_some_and(|e| e.id == segment.id) {
            line_editor(ui, app, t, st, &speakers, &labels);
            ui.add_space(space::XS);
            continue;
        }
        let color = match segment.source {
            SegmentSource::Me => t.violet,
            SegmentSource::Them | SegmentSource::File => t.muted,
        };
        let name = export::speaker(segment, &labels);
        let clock = format_clock(u64::try_from(segment.start_ms).unwrap_or(0) / 1000);
        let body = |color| TextFormat {
            font_id: FontId::new(size::BODY, egui::FontFamily::Proportional),
            color,
            ..Default::default()
        };
        let mut job = LayoutJob::default();
        job.append(
            &format!("{name}  "),
            0.0,
            TextFormat {
                font_id: FontId::new(size::BODY, theme::semibold()),
                ..body(color)
            },
        );
        job.append(segment.text.trim(), 0.0, body(t.ink));
        let current = playing_ms.is_some_and(|ms| {
            ms >= segment.start_ms && ms < segment.end_ms.max(segment.start_ms + 1)
        });
        let marked = marks
            .iter()
            .any(|m| m.covers(segment.start_ms, segment.end_ms));
        let fill = if current {
            t.surface_alt
        } else if marked {
            t.lilac
        } else {
            egui::Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(theme::radius::CONTROL))
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let clock_text = RichText::new(format!("{clock} ")).size(size::BODY);
                    if audio.is_some() {
                        let r = ui
                            .add(
                                egui::Label::new(clock_text.color(t.violet))
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_text(&listen_label)
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.clicked() {
                            listen_from = Some(segment.start_ms as f64 / 1000.0);
                        }
                    } else {
                        ui.label(clock_text.color(t.muted));
                    }
                    let side = 22.0;
                    let width = (ui.available_width() - side - space::S).max(80.0);
                    ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
                        ui.add(egui::Label::new(job).wrap());
                    });
                    if can_edit {
                        let row = ui.min_rect();
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, &edit_label)
                        });
                        let shown = ui.rect_contains_pointer(row.union(rect)) || r.has_focus();
                        if shown && ui.is_rect_visible(rect) {
                            let tint = if r.hovered() { t.ink } else { t.muted };
                            crate::icons::paint(
                                ui.painter(),
                                rect.shrink(3.0),
                                crate::icons::Icon::Pencil,
                                tint,
                            );
                        }
                        if r.on_hover_text(&edit_label)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            start_edit = Some(segment.id);
                        }
                    }
                });
            });
    }
    for mark in marks.iter().skip(next_mark) {
        mark_row(ui, app, t, mark);
    }
    put_lines_back(st, segments);
    if let (Some(secs), Some(path)) = (listen_from, audio.as_ref()) {
        crate::player::listen_at(app, path, secs);
    }
    if let Some(id) = start_edit
        && let Some(segment) = st.segments.iter().find(|s| s.id == id)
    {
        let other = if segment.source == SegmentSource::Me {
            if st.segments.iter().any(|s| s.source == SegmentSource::File) {
                SegmentSource::File
            } else {
                SegmentSource::Them
            }
        } else {
            segment.source
        };
        let who = match (segment.source, segment.speaker) {
            (SegmentSource::Me, _) => Who::Me,
            (_, Some(n)) => Who::Person(n),
            (_, None) => Who::Unknown,
        };
        st.editing = Some(LineEdit {
            id,
            text: segment.text.trim().to_owned(),
            original: segment.text.trim().to_owned(),
            who,
            other,
        });
        st.vocab_offer = touring.then(|| ("Cravoïs".into(), "VoiceCraft".into()));
    }
}

/// The editor that replaces a transcript line while it is corrected: its text and who said it.
fn line_editor(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    st: &mut DetailState,
    speakers: &[String],
    labels: &ExportLabels<'_>,
) {
    let Some(edit) = st.editing.as_mut() else {
        return;
    };
    let mut options: Vec<(Who, String)> = vec![(Who::Me, labels.me.to_owned())];
    let unknown = if edit.other == SegmentSource::File {
        labels.file
    } else {
        labels.them
    };
    options.push((Who::Unknown, unknown.to_owned()));
    let count = u32::try_from(speakers.len()).unwrap_or(0);
    for n in 0..=count {
        let label = speakers
            .get(n as usize)
            .cloned()
            .unwrap_or_else(|| app.person_label(n + 1));
        options.push((Who::Person(n), label));
    }
    let (mut save, mut cancel) = (false, false);
    widgets::card(ui, t, |ui| {
        let response = ui.add(
            TextEdit::multiline(&mut edit.text)
                .id(Id::unique(("line-edit", edit.id.0)))
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        );
        if !response.has_focus() && !response.lost_focus() && ui.memory(|m| m.focused().is_none()) {
            response.request_focus();
        }
        ui.add_space(space::S);
        ui.horizontal_wrapped(|ui| {
            let who_label = app.t("meetings-line-who");
            ui.label(widgets::small_muted(t, &who_label));
            if let Some(who) =
                widgets::dropdown(ui, ("line-who", edit.id.0), &who_label, &edit.who, &options)
            {
                edit.who = who;
            }
            save = ui
                .add(widgets::primary_button(t, &app.t("meetings-line-save")))
                .clicked();
            cancel = ui
                .add(widgets::secondary_button(t, &app.t("common-cancel")))
                .clicked();
        });
        let keys = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter) && i.modifiers.command,
                i.key_pressed(egui::Key::Escape),
            )
        });
        save |= keys.0;
        cancel |= keys.1;
    });
    if cancel {
        st.editing = None;
        return;
    }
    if !save {
        return;
    }
    save_correction(app, st);
}

/// Gives the lines taken out while drawing back to the view.
fn put_lines_back(st: &mut DetailState, lines: Vec<Segment>) {
    if st.segments.is_empty() {
        st.segments = lines;
    }
}

/// Saves the line being corrected.
fn save_correction(app: &mut CraftApp, st: &mut DetailState) {
    let Some(edit) = st.editing.take() else {
        return;
    };
    let text = edit.text.trim();
    if text.is_empty() {
        app.notice = Some(app.t("meetings-line-empty"));
        st.editing = Some(edit);
        return;
    }
    let (source, speaker) = match edit.who {
        Who::Me => (SegmentSource::Me, None),
        Who::Person(n) => (edit.other, Some(n)),
        Who::Unknown => (edit.other, None),
    };
    match app
        .shared
        .storage
        .update_segment(edit.id, text, source, speaker)
    {
        Ok(_) => {
            st.vocab_offer = super::correction::single_change(&edit.original, text);
            app.data_changed();
        }
        Err(_) => app.notice = Some(app.t("common-error-generic")),
    }
}

/// After a correction that replaced one word (or a few), offers to add it to the vocabulary so
/// the next dictations and meetings write it right.
fn vocab_offer(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, st: &mut DetailState) {
    let Some((heard, meant)) = st.vocab_offer.clone() else {
        return;
    };
    let (mut add, mut dismiss) = (false, false);
    widgets::card(ui, t, |ui| {
        ui.label(app.t_args(
            "meetings-vocab-offer",
            &[
                ("heard", heard.clone().into()),
                ("meant", meant.clone().into()),
            ],
        ));
        ui.add_space(space::S);
        ui.horizontal_wrapped(|ui| {
            add = ui
                .add(
                    widgets::primary_button(t, &app.t("meetings-vocab-offer-add"))
                        .icon(crate::icons::Icon::Plus),
                )
                .clicked();
            dismiss = ui
                .add(widgets::secondary_button(
                    t,
                    &app.t("meetings-vocab-offer-no"),
                ))
                .clicked();
        });
    });
    ui.add_space(space::S);
    if add {
        app.notice = Some(match app.shared.storage.add_vocab(&heard, &meant) {
            Ok(_) => app.t("meetings-vocab-offer-done"),
            Err(cv_storage::StorageError::VocabularyFull) => app.t_args(
                "vocab-error-full",
                &[("max", num(cv_storage::MAX_VOCABULARY as u64))],
            ),
            Err(_) => app.t("meetings-vocab-offer-exists"),
        });
        app.data_changed();
        st.vocab_offer = None;
    } else if dismiss {
        st.vocab_offer = None;
    }
}

/// Asks where to save a Markdown file, writes it, and tells the user how it went.
fn save_markdown(app: &mut CraftApp, default_name: &str, text: &str) {
    let Some(path) =
        cv_platform_macos::shell::choose_save_path(&app.t("meetings-export-title"), default_name)
    else {
        return;
    };
    app.notice = Some(match std::fs::write(&path, text) {
        Ok(()) => app.t("meetings-export-done"),
        Err(_) => app.t("meetings-export-failed"),
    });
}

/// Builds a PDF of the meeting, asks where to save it, writes it, and tells the user how it went.
fn save_pdf(app: &mut CraftApp, meeting: &Meeting, segments: &[Segment], part: PdfPart) {
    let date = format_local(meeting.started_at_ms, &app.t("datetime-format"));
    let mut shown = meeting.clone();
    shown.title = display_title(app, meeting);
    shown.my_notes = app.notes_text(meeting.id);
    let (summary, my_notes, transcript) = (
        app.t("meetings-summary"),
        app.t("meetings-my-notes"),
        app.t("meetings-transcript"),
    );
    let (me, them, file) = (
        app.me_label(),
        app.t("meeting-speaker-them"),
        app.t("meeting-speaker-file"),
    );
    let names = app
        .shared
        .storage
        .speaker_names(meeting.id)
        .unwrap_or_default();
    let speakers = crate::format::speaker_labels(segments, &names, |n| app.person_label(n));
    let labels = ExportLabels {
        summary: &summary,
        my_notes: &my_notes,
        transcript: &transcript,
        me: &me,
        them: &them,
        file: &file,
        speakers: &speakers,
    };
    let suffix = if part == PdfPart::Transcript {
        &transcript
    } else {
        &summary
    };
    let name = file_name_ext(&shown.title, suffix);
    let Some(path) =
        cv_platform_macos::shell::choose_save_path(&app.t("meetings-export-pdf-title"), &name)
    else {
        return;
    };
    let written = meeting_pdf(&shown, &date, segments, &labels, part)
        .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()));
    app.notice = Some(match written {
        Ok(()) => app.t("meetings-export-done"),
        Err(_) => app.t("meetings-export-failed"),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::Settings;
    use cv_domain::app::SharedState;
    use cv_storage::{AppPaths, NewMeeting, NewSegment, Storage};
    use std::sync::{Arc, OnceLock, RwLock};

    /// What the window does at the start of every frame, then the view.
    fn next_frame(app: &mut CraftApp, st: &mut DetailState, id: MeetingId) {
        app.state = app.shared.state.get();
        st.load(app, id);
    }

    fn correct(app: &mut CraftApp, st: &mut DetailState, text: &str, who: Who) {
        let segment = st.segments[0].clone();
        st.editing = Some(LineEdit {
            id: segment.id,
            text: text.into(),
            original: segment.text,
            who,
            other: SegmentSource::Them,
        });
        // As when drawing: the lines are taken out while the editor is shown.
        let taken = std::mem::take(&mut st.segments);
        save_correction(app, st);
        put_lines_back(st, taken);
    }

    #[test]
    fn a_corrected_line_shows_at_once_and_a_second_correction_starts_from_it() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let storage = Arc::new(Storage::open(&paths).expect("db"));
        let id = storage
            .create_meeting(NewMeeting {
                title: "M".into(),
                started_at_ms: 0,
            })
            .expect("meeting");
        storage
            .add_segment(NewSegment {
                meeting_id: id,
                source: SegmentSource::Them,
                start_ms: 0,
                end_ms: 1000,
                text: "first text".into(),
                speaker: None,
            })
            .expect("line");
        let (commands, _rx) = crossbeam_channel::unbounded();
        let mut app = CraftApp::new(crate::UiContext {
            storage: storage.clone(),
            paths,
            state: SharedState::default(),
            commands,
            settings: Arc::new(RwLock::new(Settings::default())),
            egui_slot: Arc::new(OnceLock::new()),
            system_language: cv_i18n::Lang::En,
            app_version: "test",
        })
        .expect("app");
        let mut st = DetailState::default();
        next_frame(&mut app, &mut st, id);
        correct(&mut app, &mut st, "second text", Who::Unknown);
        next_frame(&mut app, &mut st, id);
        assert_eq!(st.segments[0].text, "second text");
        // Changing only the speaker afterwards keeps the corrected text.
        let shown = st.segments[0].text.clone();
        correct(&mut app, &mut st, &shown, Who::Person(1));
        next_frame(&mut app, &mut st, id);
        let saved = &storage.list_segments(id).expect("lines")[0];
        assert_eq!(saved.text, "second text");
        assert_eq!(saved.speaker, Some(1));
        assert_eq!(st.segments[0].speaker, Some(1));
    }
}
