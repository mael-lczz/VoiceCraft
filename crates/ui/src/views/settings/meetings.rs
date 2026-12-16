//! Meetings: system audio, calls, floating panel, voices.

use cv_domain::app::Command;
use egui::Ui;

use super::toggle;
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::widgets::{self, TagKind};

pub fn show(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let label = app.t("settings-system-audio");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.capture_system_audio,
        |s, v| {
            s.meetings.capture_system_audio = v;
        },
    );
    let label = app.t("settings-detect-calls");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.detect_calls,
        |s, v| {
            s.meetings.detect_calls = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-detect-calls-hint"));
    let label = app.t("settings-open-panel");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.open_panel,
        |s, v| {
            s.meetings.open_panel = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-open-panel-hint"));
    let label = app.t("settings-identify-speakers");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.identify_speakers,
        |s, v| {
            s.meetings.identify_speakers = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-identify-speakers-hint"));
    if app.settings.meetings.identify_speakers {
        my_voice(ui, app, t);
    }
}

/// "Recognise my voice": the switch, what is known, and a button to forget it.
fn my_voice(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let label = app.t("settings-my-voice");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.learn_my_voice,
        |s, v| {
            s.meetings.learn_my_voice = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-my-voice-hint"));
    let progress = app.state.my_voice;
    ui.horizontal(|ui| {
        let (key, kind) = if progress >= 1.0 {
            ("settings-my-voice-known", TagKind::Mint)
        } else {
            ("settings-my-voice-learning", TagKind::Sun)
        };
        widgets::tag(ui, t, &app.t(key), kind);
        if progress > 0.0
            && ui
                .add(widgets::secondary_button(t, &app.t("settings-my-voice-forget")).small())
                .clicked()
        {
            app.send(Command::ForgetMyVoice);
        }
    });
    ui.add_space(space::S);
}
