//! Floating meeting panel (D3): a small always-on-top window shown while a meeting records.
//!
//! Closing it only hides it. Stopping the meeting is the Stop button (here or in the main
//! window); the panel disappears when `LiveState.meeting` becomes `None`.

use cv_domain::MeetingId;
use cv_domain::app::{Command, LiveMeeting};
use egui::{Align, Context, Frame, Layout, Margin, RichText, Ui, ViewportBuilder, ViewportId};
use egui::{ViewportCommand, WindowLevel};

use crate::app::{CraftApp, Section};
use crate::theme::{self, Tokens, size, space};
use crate::views::meetings::export::{elapsed_secs, format_clock, now_unix_ms};
use crate::widgets;

const PANEL_SIZE: [f32; 2] = [320.0, 420.0];
/// Height of the live transcript area.
const TRANSCRIPT_HEIGHT: f32 = 200.0;
/// Most recent segments kept in the panel.
const TRANSCRIPT_SEGMENTS: usize = 30;
const SCREEN_MARGIN: f32 = 16.0;
const TOP_OFFSET: f32 = 48.0;

#[derive(Debug, Default)]
pub struct PanelState {
    /// Meeting for which the user closed the panel (a new meeting shows it again).
    closed_for: Option<MeetingId>,
    /// Live transcript: (speaker is me, text), most recent last.
    transcript: Vec<(bool, String)>,
    /// (meeting, data version) the transcript was loaded for.
    loaded: Option<(MeetingId, u64)>,
}

impl PanelState {
    /// Whether the panel is visible for the given recording meeting.
    pub fn visible_for(&self, live: Option<MeetingId>) -> bool {
        live.is_some() && self.closed_for != live
    }

    pub fn close_for(&mut self, id: MeetingId) {
        self.closed_for = Some(id);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelAction {
    Stop,
    SetMuted(bool),
    OpenMeeting,
    AllMeetings,
    Closed,
}

/// Top-left corner that puts the panel near the top-right of the screen.
pub fn panel_position(monitor_width: f32) -> egui::Pos2 {
    egui::pos2(
        (monitor_width - PANEL_SIZE[0] - SCREEN_MARGIN).max(0.0),
        TOP_OFFSET,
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
        if !self.panel.visible_for(Some(live.id)) {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        let version = (live.id, self.state.data_version);
        if self.panel.loaded != Some(version) {
            let segments = self
                .shared
                .storage
                .list_segments(live.id)
                .unwrap_or_default();
            let skip = segments.len().saturating_sub(TRANSCRIPT_SEGMENTS);
            self.panel.transcript = segments
                .into_iter()
                .skip(skip)
                .map(|s| (s.source == cv_storage::SegmentSource::Me, s.text))
                .collect();
            self.panel.loaded = Some(version);
        }
        let mut builder = ViewportBuilder::default()
            .with_title(self.t("panel-title"))
            .with_inner_size(PANEL_SIZE)
            .with_resizable(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        if let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
            builder = builder.with_position(panel_position(monitor.x));
        }
        let t = theme::tokens(ctx);
        let mut actions = Vec::new();
        let view = &*self;
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("meeting-panel"),
            builder,
            |ui, _class| {
                if ui.input(|i| i.viewport().close_requested()) {
                    actions.push(PanelAction::Closed);
                }
                egui::CentralPanel::default()
                    .frame(
                        Frame::new()
                            .fill(t.canvas)
                            .inner_margin(Margin::same(space::M as i8)),
                    )
                    .show(ui, |ui| draw(ui, view, &t, &live, &mut actions));
            },
        );
        for action in actions {
            self.apply_panel_action(ctx, live.id, action);
        }
    }

    fn apply_panel_action(&mut self, ctx: &Context, id: MeetingId, action: PanelAction) {
        match action {
            PanelAction::Stop => self.send(Command::StopMeeting),
            PanelAction::SetMuted(muted) => self.send(Command::SetMeetingMicMuted(muted)),
            PanelAction::Closed => self.panel.close_for(id),
            PanelAction::OpenMeeting => {
                self.section = Section::Meetings;
                self.requested_meeting = Some(id);
                bring_main_window_forward(ctx);
            }
            PanelAction::AllMeetings => {
                self.panel.close_for(id);
                self.section = Section::Meetings;
                self.requested_meeting = None;
                self.meetings.open = None;
                bring_main_window_forward(ctx);
            }
        }
    }
}

fn bring_main_window_forward(ctx: &Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
    ctx.request_repaint_of(ViewportId::ROOT);
}

fn draw(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    live: &LiveMeeting,
    actions: &mut Vec<PanelAction>,
) {
    ui.spacing_mut().item_spacing.y = space::S;
    ui.horizontal(|ui| {
        let secs = elapsed_secs(live.started_at_ms, now_unix_ms());
        widgets::pulse_dot(ui, t);
        ui.label(
            RichText::new(format_clock(secs))
                .font(egui::FontId::new(size::DISPLAY + 4.0, theme::serif()))
                .color(t.danger_text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(widgets::small_muted(
                t,
                app.t_args(
                    "meetings-live-pending",
                    &[("count", live.pending_segments.into())],
                ),
            ));
        });
    });
    transcript(ui, app, t);
    ui.horizontal(|ui| {
        let toggle = if live.mic_muted {
            app.t("meetings-live-unmute")
        } else {
            app.t("meetings-live-mute")
        };
        if ui
            .add(widgets::secondary_button(t, &toggle).small())
            .clicked()
        {
            actions.push(PanelAction::SetMuted(!live.mic_muted));
        }
        if ui
            .add(widgets::danger_button(t, &app.t("meetings-live-stop")).small())
            .clicked()
        {
            actions.push(PanelAction::Stop);
        }
    });
    let full = egui::vec2(ui.available_width(), theme::SMALL_CONTROL_HEIGHT);
    if ui
        .add_sized(
            full,
            widgets::primary_button(t, &app.t("panel-open")).small(),
        )
        .clicked()
    {
        actions.push(PanelAction::OpenMeeting);
    }
    if ui
        .add_sized(
            full,
            widgets::secondary_button(t, &app.t("panel-all-meetings")).small(),
        )
        .clicked()
    {
        actions.push(PanelAction::AllMeetings);
    }
}

/// The last transcribed segments, newest at the bottom (scrolls by itself).
fn transcript(ui: &mut Ui, app: &CraftApp, t: &Tokens) {
    widgets::card(ui, t, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("panel-transcript")
            .max_height(TRANSCRIPT_HEIGHT)
            .min_scrolled_height(TRANSCRIPT_HEIGHT)
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if app.panel.transcript.is_empty() {
                    ui.label(widgets::small_muted(t, app.t("panel-transcript-waiting")));
                }
                for (me, text) in &app.panel.transcript {
                    let who = app.t(if *me {
                        "meeting-speaker-me"
                    } else {
                        "meeting-speaker-them"
                    });
                    ui.label(
                        RichText::new(who)
                            .size(size::SMALL)
                            .family(theme::semibold())
                            .color(t.muted),
                    );
                    ui.label(RichText::new(text).size(size::SMALL).color(t.ink));
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn position_is_top_right() {
        let pos = panel_position(1440.0);
        assert_eq!(pos.x, 1440.0 - PANEL_SIZE[0] - 16.0);
        assert_eq!(pos.y, TOP_OFFSET);
        assert_eq!(panel_position(100.0).x, 0.0);
    }
}
