//! Floating meeting panel (D3): an always-on-top column at the right of the screen, as tall as
//! the screen, shown while a meeting records.
//!
//! Closing it only hides it. Stopping the meeting is the Stop button (here or in the main
//! window); the panel disappears when `LiveState.meeting` becomes `None`.

use cv_domain::MeetingId;
use cv_domain::app::{Command, LiveMeeting, Permission, PrivacyPaneId};
use egui::WindowLevel;
use egui::{Context, Frame, Margin, RichText, Ui, ViewportBuilder, ViewportId};

use crate::app::{CraftApp, Section};
use crate::theme::{self, Tokens, size, space};
use crate::views::meetings::export::{format_clock, now_unix_ms};
use crate::widgets::{self, TagKind};

const PANEL_WIDTH: f32 = 430.0;
/// Height when the screen cannot be measured.
const FALLBACK_HEIGHT: f32 = 600.0;
/// Font size of the timer.
const TIMER_SIZE: f32 = 30.0;
/// Most recent segments kept in the panel.
const TRANSCRIPT_SEGMENTS: usize = 30;
/// Space between the panel and the edges of the usable screen (menu bar, Dock, right edge).
const SCREEN_MARGIN: f32 = 12.0;
/// Top offset when the screen cannot be measured (under the menu bar).
const TOP_OFFSET: f32 = 48.0;

#[derive(Debug, Default)]
pub struct PanelState {
    /// Meeting for which the user closed the panel (a new meeting shows it again).
    closed_for: Option<MeetingId>,
    /// Meeting whose first appearance was settled (opened by itself, or not: setting).
    settled_for: Option<MeetingId>,
    /// Live transcript: (label of the other participant, `None` for me; text), most recent last.
    transcript: Vec<(Option<String>, String)>,
    /// (meeting, data version) the transcript was loaded for.
    loaded: Option<(MeetingId, u64)>,
    /// 0 transcript, 1 notes, 2 chat.
    tab: usize,
    /// Questions and answers about the meeting in progress.
    chat: Vec<cv_storage::ChatMessage>,
    chat_box: crate::views::meetings::chat::ChatBox,
    /// The panel window was set to show on every desktop (redone each time it is created).
    on_all_spaces: bool,
}

impl PanelState {
    /// Whether the panel is visible for the given recording meeting.
    pub fn visible_for(&self, live: Option<MeetingId>) -> bool {
        live.is_some() && self.closed_for != live
    }

    pub fn close_for(&mut self, id: MeetingId) {
        self.closed_for = Some(id);
        // The window goes away; the next one must be set again.
        self.on_all_spaces = false;
    }

    /// The first time `id` is seen: leaves the panel closed unless it opens by itself.
    fn settle(&mut self, id: MeetingId, open: bool) {
        if self.settled_for != Some(id) {
            self.settled_for = Some(id);
            if !open {
                self.close_for(id);
            }
        }
    }

    /// Shows the panel again for that meeting after the user closed it.
    pub fn reopen_for(&mut self, id: MeetingId) {
        self.settled_for = Some(id);
        if self.closed_for == Some(id) {
            self.closed_for = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelAction {
    Stop,
    SetMuted(bool),
    SetPaused(bool),
    OpenMeeting,
    AllMeetings,
    Closed,
    AllowSystemAudio,
}

/// Writes `what` and the state of every app window to the diagnostic log.
fn log_windows(what: &str) {
    let windows = cv_platform_macos::shell::window_report().join(" | ");
    cv_storage::diagnostic::log("panel", &format!("{what} — {windows}"));
}

/// Time until the meeting clock shows the next second (plus a small margin so the frame lands
/// after the change).
fn until_next_second(started_at_ms: u64, now_ms: u64) -> std::time::Duration {
    let into = now_ms.saturating_sub(started_at_ms) % 1000;
    std::time::Duration::from_millis(1000 - into + 15)
}

/// Top-left corner and size of the panel: against the right edge of the usable screen area
/// (`[x, y, width, height]`, without the menu bar and the Dock), from its top to its bottom.
fn panel_frame(area: [f32; 4]) -> (egui::Pos2, egui::Vec2) {
    let [x, y, width, height] = area;
    let pos = egui::pos2(
        (x + width - PANEL_WIDTH - SCREEN_MARGIN).max(x),
        y + SCREEN_MARGIN,
    );
    let height = (height - 2.0 * SCREEN_MARGIN).max(FALLBACK_HEIGHT.min(height));
    (pos, egui::vec2(PANEL_WIDTH, height))
}

/// Frame of the panel when only the monitor width is known.
fn fallback_frame(monitor_width: f32) -> (egui::Pos2, egui::Vec2) {
    (
        egui::pos2(
            (monitor_width - PANEL_WIDTH - SCREEN_MARGIN).max(0.0),
            TOP_OFFSET,
        ),
        egui::vec2(PANEL_WIDTH, FALLBACK_HEIGHT),
    )
}

impl CraftApp {
    /// Draws the panel when a meeting records and the user did not close it.
    pub fn show_meeting_panel(&mut self, ctx: &Context) {
        let live = self.state.meeting.clone();
        let Some(live) = live else {
            self.panel = PanelState::default();
            return;
        };
        self.panel
            .settle(live.id, self.settings.meetings.open_panel);
        if !self.panel.visible_for(Some(live.id)) {
            return;
        }
        // One frame per second, just after the clock turns: the timer and the blinking dot
        // need nothing more (energy: no animation frames during long meetings).
        ctx.request_repaint_after(until_next_second(live.started_at_ms, now_unix_ms()));
        let version = (live.id, self.state.data_version);
        if self.panel.loaded != Some(version) {
            let segments = self
                .shared
                .storage
                .list_segments(live.id)
                .unwrap_or_default();
            let names = self
                .shared
                .storage
                .speaker_names(live.id)
                .unwrap_or_default();
            let people = crate::format::speaker_labels(&segments, &names, |n| self.person_label(n));
            let skip = segments.len().saturating_sub(TRANSCRIPT_SEGMENTS);
            self.panel.transcript = segments
                .into_iter()
                .skip(skip)
                .map(|s| {
                    let who = match s.source {
                        cv_storage::SegmentSource::Me => None,
                        _ => Some(
                            s.speaker
                                .and_then(|n| people.get(usize::try_from(n).ok()?).cloned())
                                .unwrap_or_else(|| self.t("meeting-speaker-them")),
                        ),
                    };
                    (who, s.text)
                })
                .collect();
            self.panel.chat = self.shared.storage.list_chat(live.id).unwrap_or_default();
            self.panel.loaded = Some(version);
        }
        // The title stays set (it finds the window) but is not shown: the content runs under
        // the clear title bar, round the window buttons.
        let mut builder = ViewportBuilder::default()
            .with_title(self.t("panel-title"))
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_fullsize_content_view(true)
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        let frame = cv_platform_macos::shell::usable_screen_area()
            .map(panel_frame)
            .or_else(|| {
                ctx.input(|i| i.viewport().monitor_size)
                    .map(|m| fallback_frame(m.x))
            });
        match frame {
            Some((pos, size)) => builder = builder.with_position(pos).with_inner_size(size),
            None => builder = builder.with_inner_size([PANEL_WIDTH, FALLBACK_HEIGHT]),
        }
        let t = theme::tokens(ctx);
        let mut actions = Vec::new();
        let view = &mut *self;
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("meeting-panel"),
            builder,
            |ui, _class| {
                if ui.input(|i| i.viewport().close_requested()) {
                    actions.push(PanelAction::Closed);
                }
                draw(ui, view, &t, &live, &mut actions);
                widgets::window_drag_band(ui);
            },
        );
        // Every frame (one per second): the window may be created again by the toolkit, and the
        // setting must follow it. Cheap: a few windows to look at.
        let set = cv_platform_macos::spaces::set_window_on_all_spaces(&self.t("panel-title"));
        if set != self.panel.on_all_spaces {
            self.panel.on_all_spaces = set;
            log_windows(&format!("panel on every desktop: {set}"));
        }
        for action in actions {
            self.apply_panel_action(ctx, live.id, action);
        }
    }

    fn apply_panel_action(&mut self, ctx: &Context, id: MeetingId, action: PanelAction) {
        match action {
            PanelAction::Stop => {
                self.send(Command::StopMeeting);
                // Show the meeting just recorded in the main window.
                self.section = Section::Meetings;
                self.requested_meeting = Some(id);
                self.show_main_window(ctx);
                log_windows("stop from the panel: main window brought back");
            }
            PanelAction::SetMuted(muted) => self.send(Command::SetMeetingMicMuted(muted)),
            PanelAction::SetPaused(paused) => self.send(Command::SetMeetingPaused(paused)),
            PanelAction::Closed => self.panel.close_for(id),
            PanelAction::AllowSystemAudio => {
                if self.state.system_audio_permission == Permission::NotAsked {
                    self.send(Command::RequestSystemAudio);
                } else {
                    self.send(Command::OpenPrivacyPane(PrivacyPaneId::AudioCapture));
                }
            }
            PanelAction::OpenMeeting => {
                self.section = Section::Meetings;
                self.requested_meeting = Some(id);
                self.show_main_window(ctx);
            }
            PanelAction::AllMeetings => {
                self.panel.close_for(id);
                self.section = Section::Meetings;
                self.requested_meeting = None;
                self.meetings.open = None;
                self.show_main_window(ctx);
            }
        }
    }
}

/// Fixed content of the panel: header on top, buttons at the bottom, transcript in between.
fn draw(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    live: &LiveMeeting,
    actions: &mut Vec<PanelAction>,
) {
    let margin = Margin::same(space::M as i8);
    egui::Panel::bottom("panel-controls")
        .frame(
            Frame::new()
                .fill(t.canvas)
                .inner_margin(Margin { top: 0, ..margin }),
        )
        .show_separator_line(false)
        .show(ui, |ui| controls(ui, app, t, live, actions));
    // The window buttons sit in the clear title bar, above the timer.
    let top = widgets::titlebar_height(ui.ctx()).round() as i8;
    egui::CentralPanel::default()
        .frame(Frame::new().fill(t.canvas).inner_margin(Margin {
            top,
            bottom: space::S as i8,
            ..margin
        }))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = space::S;
            header(ui, app, t, live);
            paused_note(ui, app, t, live);
            mic_lost_warning(ui, app, t, live);
            if !live.is_paused() {
                system_audio_warning(ui, app, t, live, actions);
            }
            let labels = [
                app.t("panel-tab-transcript"),
                app.t("panel-tab-notes"),
                app.t("panel-tab-chat"),
            ];
            if let Some(index) = widgets::segmented(ui, t, &labels, app.panel.tab) {
                app.panel.tab = index;
                app.panel.chat_box.focus = index == 2;
            }
            match app.panel.tab {
                1 => panel_notes(ui, app, t, live),
                2 => panel_chat(ui, app, t, live),
                _ => transcript(ui, app, t),
            }
        });
}

/// The user's notes for the meeting in progress (the same text as the meeting's "My notes").
fn panel_notes(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, live: &LiveMeeting) {
    ui.label(widgets::small_muted(t, app.t("panel-notes-hint")));
    crate::notes::editor(ui, app, t, live.id, "panel");
}

/// Questions about the meeting in progress (same chat as the meeting's Chat tab).
fn panel_chat(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, live: &LiveMeeting) {
    use crate::views::meetings::chat;
    let answering = match &app.state.ai {
        Some(cv_domain::app::AiTask::Answering { meeting, partial }) if *meeting == live.id => {
            Some(partial.clone())
        }
        _ => None,
    };
    let messages = std::mem::take(&mut app.panel.chat);
    let mut chat_box = std::mem::take(&mut app.panel.chat_box);
    let data = chat::ChatData {
        scope: live.id.0 + 1_000_000,
        messages: &messages,
        answering,
        empty_body: app.t("panel-chat-empty"),
        clear_body: app.t("meetings-chat-clear-body"),
        hint: app.t("meetings-chat-hint"),
        compact: true,
    };
    match chat::show(ui, app, t, &mut chat_box, &data) {
        Some(chat::ChatEvent::Send(question)) => app.send(Command::AskMeeting {
            meeting: live.id,
            question,
        }),
        Some(chat::ChatEvent::Clear) => app.send(Command::ClearMeetingChat(live.id)),
        None => {}
    }
    app.panel.chat = messages;
    app.panel.chat_box = chat_box;
}

/// Live dot and timer on one line (a "Paused" tag and a still timer while paused), pending
/// segments as a small tag below.
fn header(ui: &mut Ui, app: &CraftApp, t: &Tokens, live: &LiveMeeting) {
    ui.horizontal(|ui| {
        let secs = live.elapsed_ms(now_unix_ms()) / 1000;
        let paused = live.is_paused();
        if !paused {
            widgets::blink_dot(ui, t, secs.is_multiple_of(2));
        }
        ui.label(
            RichText::new(format_clock(secs))
                .font(egui::FontId::new(TIMER_SIZE, theme::serif()))
                .color(if paused { t.muted } else { t.danger_text }),
        );
        if paused {
            widgets::tag(ui, t, &app.t("meetings-live-paused"), TagKind::Sun);
        } else {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mark = ui
                    .add(widgets::secondary_button(t, &app.t("meetings-mark")).small())
                    .on_hover_text(app.t("meetings-mark-hint"));
                if mark.clicked() {
                    app.send(Command::MarkMoment);
                }
            });
        }
    });
    if live.pending_segments > 0 {
        let text = app.t_args(
            "meetings-live-pending",
            &[("count", live.pending_segments.into())],
        );
        ui.add(egui::Label::new(widgets::small_muted(t, text)).wrap());
    }
}

/// Shown while the meeting is paused: nothing is recorded, the computer can be closed.
fn paused_note(ui: &mut Ui, app: &CraftApp, t: &Tokens, live: &LiveMeeting) {
    if !live.is_paused() {
        return;
    }
    Frame::new()
        .fill(t.sun)
        .corner_radius(14)
        .inner_margin(Margin::same(space::S as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(app.t("meetings-live-paused-note"))
                        .size(size::SMALL)
                        .color(t.ink),
                )
                .wrap(),
            );
        });
    ui.add_space(space::XS);
}

/// Shown while the microphone is gone (the meeting looks for it again).
fn mic_lost_warning(ui: &mut Ui, app: &CraftApp, t: &Tokens, live: &LiveMeeting) {
    if !live.mic_lost {
        return;
    }
    Frame::new()
        .fill(t.sun)
        .corner_radius(14)
        .inner_margin(Margin::same(space::S as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(app.t("panel-mic-lost"))
                        .size(size::SMALL)
                        .color(t.ink),
                )
                .wrap(),
            );
        });
    ui.add_space(space::XS);
}

/// Shown when the other participants cannot be heard (System Audio Recording not allowed).
fn system_audio_warning(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    live: &LiveMeeting,
    actions: &mut Vec<PanelAction>,
) {
    if live.capturing_system_audio || !app.settings.meetings.capture_system_audio {
        return;
    }
    Frame::new()
        .fill(t.sun)
        .corner_radius(14)
        .inner_margin(Margin::same(space::S as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(app.t("panel-system-audio-missing"))
                        .size(size::SMALL)
                        .color(t.ink),
                )
                .wrap(),
            );
            if ui
                .add(widgets::primary_button(t, &app.t("panel-system-audio-allow")).small())
                .clicked()
            {
                actions.push(PanelAction::AllowSystemAudio);
            }
        });
}

/// Mute and Pause on one row, then Stop, then two full-width buttons.
fn controls(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    live: &LiveMeeting,
    actions: &mut Vec<PanelAction>,
) {
    ui.spacing_mut().item_spacing = egui::vec2(space::S, space::S);
    let toggle = if live.mic_muted {
        app.t("meetings-live-unmute")
    } else {
        app.t("meetings-live-mute")
    };
    let paused = live.is_paused();
    let (pause_label, pause_icon) = if paused {
        (app.t("meetings-live-resume"), crate::icons::Icon::Play)
    } else {
        (app.t("meetings-live-pause"), crate::icons::Icon::Pause)
    };
    ui.columns(2, |columns| {
        if columns[0]
            .add_enabled(
                !paused,
                widgets::secondary_button(t, &toggle)
                    .small()
                    .icon(if live.mic_muted {
                        crate::icons::Icon::Mic
                    } else {
                        crate::icons::Icon::MicOff
                    })
                    .fill(),
            )
            .clicked()
        {
            actions.push(PanelAction::SetMuted(!live.mic_muted));
        }
        if columns[1]
            .add(
                widgets::secondary_button(t, &pause_label)
                    .small()
                    .icon(pause_icon)
                    .fill(),
            )
            .clicked()
        {
            actions.push(PanelAction::SetPaused(!paused));
        }
    });
    if ui
        .add(
            widgets::danger_button(t, &app.t("panel-stop"))
                .icon(crate::icons::Icon::Stop)
                .small()
                .fill(),
        )
        .clicked()
    {
        actions.push(PanelAction::Stop);
    }
    if ui
        .add(
            widgets::primary_button(t, &app.t("panel-open"))
                .icon(crate::icons::Icon::Window)
                .small()
                .fill(),
        )
        .clicked()
    {
        actions.push(PanelAction::OpenMeeting);
    }
    if ui
        .add(
            widgets::secondary_button(t, &app.t("panel-all-meetings"))
                .icon(crate::icons::Icon::Meetings)
                .small()
                .fill(),
        )
        .clicked()
    {
        actions.push(PanelAction::AllMeetings);
    }
}

/// The last transcribed segments, newest at the bottom; fills the remaining height and scrolls.
fn transcript(ui: &mut Ui, app: &CraftApp, t: &Tokens) {
    let padding = space::M;
    let height = (ui.available_height() - 2.0 * padding - 2.0).max(0.0);
    widgets::card_frame(t, t.surface)
        .inner_margin(Margin::same(padding as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt("panel-transcript")
                .max_height(height)
                .min_scrolled_height(height)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if app.panel.transcript.is_empty() {
                        ui.add(
                            egui::Label::new(widgets::small_muted(
                                t,
                                app.t("panel-transcript-waiting"),
                            ))
                            .wrap(),
                        );
                    }
                    // Each turn: the name right above its words, more room between turns.
                    ui.spacing_mut().item_spacing.y = space::M;
                    for (other, text) in &app.panel.transcript {
                        let who = other.clone().unwrap_or_else(|| app.me_label());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new(who)
                                    .size(size::SMALL)
                                    .family(theme::semibold())
                                    .color(t.muted),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(text).size(size::SMALL).color(t.ink),
                                )
                                .wrap(),
                            );
                        });
                    }
                });
        });
}

/// Whether the dev preview shows the panel content in the main window
/// (`VOICECRAFT_PREVIEW_PANEL=1`, used by the snapshot tour).
pub fn preview_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VOICECRAFT_PREVIEW_PANEL").is_some())
}

/// Dev preview: draws the real panel content with a fake meeting and transcript.
pub fn show_preview(ui: &mut Ui, app: &mut CraftApp) {
    if app.panel.transcript.is_empty() {
        app.panel.transcript = [
            (true, "Let's start with the release plan."),
            (
                false,
                "The beta is ready, we only wait for the legal review.",
            ),
            (true, "Good. Anna, can you send the notes to the team?"),
            (false, "Yes, I will send them tomorrow morning."),
            (true, "Perfect, then we are done for today."),
            (
                false,
                "One last thing: the invoice for the venue is still open.",
            ),
        ]
        .into_iter()
        .map(|(me, text)| ((!me).then(|| app.person_label(1)), text.to_owned()))
        .collect();
    }
    let live = LiveMeeting {
        id: MeetingId(1),
        started_at_ms: now_unix_ms().saturating_sub(11_000),
        mic_muted: false,
        mic_lost: std::env::var_os("VOICECRAFT_PREVIEW_MIC_LOST").is_some(),
        pending_segments: 1,
        // Shows the "only your microphone" warning, to check its layout.
        capturing_system_audio: std::env::var_os("VOICECRAFT_PREVIEW_NO_SYSTEM_AUDIO").is_none(),
        paused_ms: 0,
        // VOICECRAFT_PREVIEW_PAUSED=1 shows a paused meeting.
        paused_since_ms: std::env::var_os("VOICECRAFT_PREVIEW_PAUSED")
            .is_some()
            .then(|| now_unix_ms().saturating_sub(4_000)),
        paused_by_sleep: false,
        resume_offer_hidden_at: None,
    };
    // VOICECRAFT_PREVIEW_PANEL=notes shows the notes tab.
    if std::env::var("VOICECRAFT_PREVIEW_PANEL").as_deref() == Ok("notes") {
        app.panel.tab = 1;
    }
    let t = theme::tokens(ui.ctx());
    let mut actions = Vec::new();
    draw(ui, app, &t, &live, &mut actions);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_shows_the_panel_again() {
        let mut p = PanelState::default();
        p.close_for(MeetingId(3));
        assert!(!p.visible_for(Some(MeetingId(3))));
        p.reopen_for(MeetingId(3));
        assert!(p.visible_for(Some(MeetingId(3))));
    }

    #[test]
    fn the_panel_opens_by_itself_only_when_asked() {
        let id = MeetingId(4);
        let mut p = PanelState::default();
        p.settle(id, true);
        assert!(p.visible_for(Some(id)));
        let mut p = PanelState::default();
        p.settle(id, false);
        assert!(!p.visible_for(Some(id)));
        // A click on the pill shows it, for good.
        p.reopen_for(id);
        p.settle(id, false);
        assert!(p.visible_for(Some(id)));
        // Clicked before the panel saw the meeting.
        let mut p = PanelState::default();
        p.reopen_for(id);
        p.settle(id, false);
        assert!(p.visible_for(Some(id)));
    }

    #[test]
    fn closing_hides_only_that_meeting() {
        let mut panel = PanelState::default();
        assert!(!panel.visible_for(None));
        assert!(panel.visible_for(Some(MeetingId(1))));
        panel.close_for(MeetingId(1));
        assert!(!panel.visible_for(Some(MeetingId(1))));
        assert!(panel.visible_for(Some(MeetingId(2))));
    }

    #[test]
    fn the_panel_wakes_just_after_each_second() {
        let ms = |d: std::time::Duration| d.as_millis();
        assert_eq!(ms(until_next_second(10_000, 10_000)), 1015);
        assert_eq!(ms(until_next_second(10_000, 10_990)), 25);
        assert_eq!(ms(until_next_second(10_000, 12_400)), 615);
        // A clock earlier than the start never panics.
        assert_eq!(ms(until_next_second(10_000, 9_000)), 1015);
    }

    #[test]
    fn closing_forgets_the_desktop_setting() {
        let mut p = PanelState {
            on_all_spaces: true,
            ..PanelState::default()
        };
        p.close_for(MeetingId(1));
        assert!(!p.on_all_spaces);
    }

    #[test]
    fn the_panel_takes_the_whole_height_on_the_right() {
        // 1440 × 900 screen, menu bar 33 points, Dock 70 points at the bottom.
        let (pos, size) = panel_frame([0.0, 33.0, 1440.0, 797.0]);
        assert_eq!(pos.x, 1440.0 - PANEL_WIDTH - SCREEN_MARGIN);
        assert_eq!(pos.y, 33.0 + SCREEN_MARGIN);
        assert_eq!(size, egui::vec2(PANEL_WIDTH, 797.0 - 2.0 * SCREEN_MARGIN));
        // A second screen on the left of the main one.
        let (pos, _) = panel_frame([-1920.0, 25.0, 1920.0, 1055.0]);
        assert_eq!(pos.x, -PANEL_WIDTH - SCREEN_MARGIN);
        // A screen narrower than the panel keeps it inside.
        let (pos, _) = panel_frame([0.0, 25.0, 300.0, 500.0]);
        assert_eq!(pos.x, 0.0);
    }

    #[test]
    fn without_a_screen_the_panel_keeps_its_old_place() {
        let (pos, size) = fallback_frame(1440.0);
        assert_eq!(
            pos,
            egui::pos2(1440.0 - PANEL_WIDTH - SCREEN_MARGIN, TOP_OFFSET)
        );
        assert_eq!(size, egui::vec2(PANEL_WIDTH, FALLBACK_HEIGHT));
        assert_eq!(fallback_frame(100.0).0.x, 0.0);
    }
}
