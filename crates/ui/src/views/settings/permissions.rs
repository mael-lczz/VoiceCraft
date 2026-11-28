//! Permissions: microphone, accessibility, system audio recording.

use cv_domain::app::{Command, Permission, PrivacyPaneId};
use egui::Ui;

use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::views::{permission_tag, permission_text};
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let mic = app.state.mic_permission;
    row(
        ui,
        app,
        t,
        &app.t("permission-mic-name"),
        &app.t("onboarding-mic-why"),
        Some(mic),
        (mic != Permission::Granted && mic != Permission::Denied)
            .then_some(Command::RequestMicrophone),
        PrivacyPaneId::Microphone,
    );
    ui.add_space(space::S);
    let accessibility = app.state.accessibility_permission;
    row(
        ui,
        app,
        t,
        &app.t("permission-accessibility-name"),
        &app.t("onboarding-accessibility-why"),
        Some(accessibility),
        (accessibility != Permission::Granted && accessibility != Permission::Denied)
            .then_some(Command::RequestAccessibility),
        PrivacyPaneId::Accessibility,
    );
    ui.add_space(space::S);
    let system_audio = app.state.system_audio_permission;
    row(
        ui,
        app,
        t,
        &app.t("permission-system-audio-name"),
        &app.t("permission-system-audio-why"),
        Some(system_audio),
        (system_audio == Permission::NotAsked).then_some(Command::RequestSystemAudio),
        PrivacyPaneId::AudioCapture,
    );
}

/// A permission card: name, state, explanation, and the buttons that apply.
#[allow(clippy::too_many_arguments)]
fn row(
    ui: &mut Ui,
    app: &CraftApp,
    t: &Tokens,
    name: &str,
    why: &str,
    state: Option<Permission>,
    request: Option<Command>,
    pane: PrivacyPaneId,
) {
    widgets::card(ui, t, |ui| {
        ui.label(
            egui::RichText::new(name)
                .size(crate::theme::size::HEADING)
                .family(crate::theme::semibold()),
        );
        if let Some(state) = state {
            ui.add_space(space::XS);
            widgets::tag(ui, t, &permission_text(app, state), permission_tag(state));
            ui.add_space(space::XS);
        }
        ui.label(widgets::muted(t, why));
        ui.add_space(space::XS);
        ui.horizontal_wrapped(|ui| {
            if let Some(command) = request
                && ui
                    .add(widgets::primary_button(t, &app.t("permission-allow")))
                    .clicked()
            {
                app.send(command);
            }
            if ui
                .add(widgets::secondary_button(
                    t,
                    &app.t("permission-open-settings"),
                ))
                .clicked()
            {
                app.send(Command::OpenPrivacyPane(pane));
            }
        });
        if pane == PrivacyPaneId::Accessibility && state == Some(Permission::Denied) {
            crate::views::accessibility_denied_help(ui, app, t);
        }
    });
}
