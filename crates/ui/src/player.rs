//! In-app player for meeting recordings: one file at a time, with a play/pause button, a seek
//! bar that can be clicked or dragged, and the elapsed / total time.
//!
//! The bar is drawn by the screen that shows the recording. Playback stops by itself as soon
//! as no screen draws its bar any more (another page, the window put away).

use std::path::Path;
use std::time::Duration;

use cv_platform_macos::player::AudioPlayer;
use egui::{CornerRadius, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2};

use crate::app::CraftApp;
use crate::icons::{self, Icon};
use crate::theme::{Tokens, radius, space};
use crate::views::meetings::export::format_clock;
use crate::widgets;

/// How often the bar moves while sound plays.
const TICK: Duration = Duration::from_millis(100);
/// Diameter of the round play/pause button.
const BUTTON: f32 = 36.0;

/// The recording being listened to.
#[derive(Debug)]
pub struct Playback {
    player: AudioPlayer,
    /// A screen drew this player's bar since the last check.
    shown: bool,
}

/// True when `path` is loaded in the player (playing or paused).
pub fn is_open(app: &CraftApp, path: &Path) -> bool {
    app.playback
        .as_ref()
        .is_some_and(|p| p.player.path() == path)
}

/// Starts playing `path` from the start (or resumes it if it is already loaded).
pub fn listen(app: &mut CraftApp, path: &Path) {
    if !is_open(app, path) {
        app.playback = None;
        match AudioPlayer::open(path) {
            Ok(player) => {
                app.playback = Some(Playback {
                    player,
                    shown: true,
                });
            }
            Err(_) => {
                app.notice = Some(app.t("common-error-generic"));
                return;
            }
        }
    }
    if let Some(p) = &app.playback
        && !p.player.play()
    {
        app.notice = Some(app.t("common-error-generic"));
    }
}

/// Plays `path` from `secs` seconds (a line of the transcript was clicked).
pub fn listen_at(app: &mut CraftApp, path: &Path, secs: f64) {
    if !is_open(app, path) {
        listen(app, path);
    }
    if let Some(p) = &app.playback
        && p.player.path() == path
    {
        p.player.seek(secs.max(0.0));
        if !p.player.is_playing() {
            p.player.play();
        }
    }
}

/// Where the player is in `path` (seconds), when that recording is loaded.
pub fn position(app: &CraftApp, path: &Path) -> Option<f64> {
    app.playback
        .as_ref()
        .filter(|p| p.player.path() == path)
        .map(|p| p.player.position())
}

/// Loads `path` without playing, at `fraction` of its length (screenshot tour).
pub fn open_paused(app: &mut CraftApp, path: &Path, fraction: f64) {
    app.playback = AudioPlayer::open(path).ok().map(|player| {
        player.seek(player.duration() * fraction);
        Playback {
            player,
            shown: true,
        }
    });
}

/// Stops and unloads `path` if it is the one in the player (before deleting the file).
pub fn stop(app: &mut CraftApp, path: &Path) {
    if is_open(app, path) {
        app.playback = None;
    }
}

/// Stops everything (before deleting several files at once).
pub fn stop_all(app: &mut CraftApp) {
    app.playback = None;
}

/// Called once per frame before drawing: stops the sound when no screen showed its bar
/// during the previous frame.
pub fn end_unseen(app: &mut CraftApp) {
    if let Some(p) = &mut app.playback {
        if p.shown {
            p.shown = false;
        } else {
            app.playback = None;
        }
    }
}

/// Draws the player bar for `path` if it is the recording being listened to.
pub fn bar(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, path: &Path) {
    if !is_open(app, path) {
        return;
    }
    let (play_label, pause_label, seek_label, close_label) = (
        app.t("player-play"),
        app.t("player-pause"),
        app.t("player-seek"),
        app.t("player-close"),
    );
    let Some(playback) = &mut app.playback else {
        return;
    };
    playback.shown = true;
    let player = &playback.player;
    let playing = player.is_playing();
    let duration = player.duration();
    let mut close = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::M;
        let (icon, label) = if playing {
            (Icon::Pause, &pause_label)
        } else {
            (Icon::Play, &play_label)
        };
        if round_button(ui, t, icon, label).clicked() {
            if playing {
                player.pause();
            } else {
                player.play();
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if close_button(ui, t, &close_label).clicked() {
                close = true;
            }
            let time = format!(
                "{} / {}",
                format_clock(player.position() as u64),
                format_clock(duration.round() as u64)
            );
            ui.label(widgets::small_muted(t, time));
            if let Some(secs) = seek_bar(ui, t, player.position(), duration, &seek_label) {
                player.seek(secs);
            }
        });
    });
    if close {
        app.playback = None;
    } else if playing {
        ui.ctx().request_repaint_after(TICK);
    }
}

/// Filled round button with a single icon.
fn round_button(ui: &mut Ui, t: &Tokens, icon: Icon, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() {
            t.ink.lerp_to_gamma(t.violet, 0.35)
        } else {
            t.ink
        };
        ui.painter()
            .circle_filled(rect.center(), BUTTON / 2.0, fill);
        icons::paint(ui.painter(), rect.shrink(10.0), icon, t.on_ink);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Small round icon button without fill (a light disc on hover) that closes the player.
fn close_button(ui: &mut Ui, t: &Tokens, label: &str) -> Response {
    let side = 28.0;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .circle_filled(rect.center(), side / 2.0, t.surface_alt);
        }
        icons::paint(ui.painter(), rect.shrink(6.0), Icon::Close, t.muted);
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pill track with a violet fill and a knob; returns a new position (seconds) when the user
/// clicks or drags on it.
fn seek_bar(ui: &mut Ui, t: &Tokens, position: f64, duration: f64, label: &str) -> Option<f64> {
    let height = BUTTON;
    let width = ui.available_width().max(60.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let fraction = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    response.widget_info(|| WidgetInfo::slider(true, position, label));
    let mut target = None;
    if (response.clicked() || response.dragged())
        && let Some(pos) = response.interact_pointer_pos()
        && duration > 0.0
    {
        let f = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        target = Some(f64::from(f) * duration);
    }
    if ui.is_rect_visible(rect) {
        let shown = target.map_or(fraction, |s| (s / duration) as f32);
        let track_h = 6.0;
        let track = egui::Rect::from_center_size(rect.center(), vec2(rect.width(), track_h));
        let round = CornerRadius::same(radius::PILL);
        let painter = ui.painter();
        painter.rect_filled(track, round, t.surface_alt);
        painter.rect_stroke(track, round, Stroke::new(1.0, t.line), StrokeKind::Inside);
        let knob_x = track.left() + track.width() * shown;
        if shown > 0.0 {
            let mut fill = track;
            fill.set_right(knob_x.max(track.left() + track_h));
            painter.rect_filled(fill, round, t.violet);
        }
        let active = response.hovered() || response.dragged();
        let knob_r = if active { 8.0 } else { 6.5 };
        painter.circle_filled(egui::pos2(knob_x, track.center().y), knob_r, t.violet);
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    target
}
