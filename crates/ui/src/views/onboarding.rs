//! Onboarding: permissions, model download, first dictation.

use cv_domain::app::{Command, ModelState, Permission, PrivacyPaneId};
use egui::{Align, Layout, RichText, ScrollArea, TextEdit, Ui};

use super::{model_failure_text, model_status_text, permission_text};
use crate::app::{CraftApp, Section};
use crate::format::{format_hotkey, progress_fraction};
use crate::theme::{self, CONTROL_HEIGHT, Tokens, size, space};
use crate::widgets;

const STEPS: usize = 3;

#[derive(Default)]
pub struct OnboardingView {
    step: usize,
    try_text: String,
    auto_started: bool,
    focus_try: bool,
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.onboarding);
    view.ui(ui, app);
    // A finished onboarding resets the view for a possible later request.
    if app.showing_onboarding() {
        app.onboarding = view;
    }
}

/// Whether the Next button is enabled on a step.
fn can_advance(step: usize, model: &ModelState) -> bool {
    match step {
        0 => true,
        1 => *model == ModelState::Ready,
        _ => false,
    }
}

impl OnboardingView {
    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        widgets::page_title(ui, &t, &app.t("onboarding-title"));
        self.step_indicator(ui, app, &t);
        ui.add_space(space::S);

        // Start the download when the model step is reached and the model is missing.
        if self.step == 1 && app.state.model == ModelState::Missing && !self.auto_started {
            self.auto_started = true;
            app.send(Command::StartModelDownload);
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(space::L);
            self.footer(ui, app, &t);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ScrollArea::vertical()
                    .id_salt("onboarding-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.step {
                        0 => permissions_step(ui, app, &t),
                        1 => model_step(ui, app, &t),
                        _ => self.try_step(ui, app, &t),
                    });
            });
        });
    }

    fn step_indicator(&self, ui: &mut Ui, app: &CraftApp, t: &Tokens) {
        ui.label(widgets::small_muted(
            t,
            app.t_args(
                "onboarding-step-of",
                &[("current", (self.step + 1).into()), ("total", STEPS.into())],
            ),
        ));
        let names = [
            app.t("onboarding-step-permissions"),
            app.t("onboarding-step-model"),
            app.t("onboarding-step-try"),
        ];
        ui.horizontal(|ui| {
            for (index, name) in names.into_iter().enumerate() {
                let text = if index == self.step {
                    RichText::new(name)
                        .family(theme::semibold())
                        .color(t.accent)
                } else {
                    widgets::muted(t, name)
                };
                ui.label(text);
                ui.add_space(space::M);
            }
        });
    }

    fn footer(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            if ui
                .add_enabled(
                    self.step > 0,
                    widgets::secondary_button(t, &app.t("onboarding-back")),
                )
                .clicked()
            {
                self.step -= 1;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.step + 1 < STEPS {
                    let enabled = can_advance(self.step, &app.state.model);
                    if ui
                        .add_enabled(
                            enabled,
                            widgets::primary_button(t, &app.t("onboarding-next")),
                        )
                        .clicked()
                    {
                        self.step += 1;
                        self.focus_try = self.step + 1 == STEPS;
                    }
                } else if ui
                    .add(widgets::primary_button(t, &app.t("onboarding-finish")))
                    .clicked()
                {
                    app.edit_settings(|s| s.onboarding_done = true);
                    app.onboarding_forced = false;
                    app.section = Section::Home;
                }
            });
        });
    }

    fn try_step(&mut self, ui: &mut Ui, app: &CraftApp, t: &Tokens) {
        widgets::card(ui, t, |ui| {
            let shortcut = format_hotkey(&app.settings.dictation.hotkey);
            ui.label(
                RichText::new(shortcut)
                    .size(size::TITLE)
                    .family(theme::semibold()),
            );
            ui.label(app.t("onboarding-try-intro"));
            ui.add_space(space::S);
            let response = ui.add(
                TextEdit::multiline(&mut self.try_text)
                    .hint_text(app.t("onboarding-try-hint"))
                    .desired_width(f32::INFINITY)
                    .desired_rows(6),
            );
            if self.focus_try {
                response.request_focus();
                self.focus_try = false;
            }
        });
    }
}

fn permissions_step(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let mic = app.state.mic_permission;
    let accessibility = app.state.accessibility_permission;
    permission_row(
        ui,
        app,
        t,
        &PermissionRow {
            name: app.t("permission-mic-name"),
            why: app.t("onboarding-mic-why"),
            permission: mic,
            request: Command::RequestMicrophone,
            pane: PrivacyPaneId::Microphone,
        },
    );
    permission_row(
        ui,
        app,
        t,
        &PermissionRow {
            name: app.t("permission-accessibility-name"),
            why: app.t("onboarding-accessibility-why"),
            permission: accessibility,
            request: Command::RequestAccessibility,
            pane: PrivacyPaneId::Accessibility,
        },
    );
    if mic != Permission::Granted || accessibility != Permission::Granted {
        ui.label(widgets::error_text(
            t,
            app.t("onboarding-permissions-warning"),
        ));
    }
}

struct PermissionRow {
    name: String,
    why: String,
    permission: Permission,
    request: Command,
    pane: PrivacyPaneId,
}

fn permission_row(ui: &mut Ui, app: &CraftApp, t: &Tokens, row: &PermissionRow) {
    widgets::card(ui, t, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&row.name)
                    .size(size::HEADING)
                    .family(theme::semibold()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(permission_text(app, row.permission));
            });
        });
        ui.label(widgets::muted(t, &row.why));
        if row.permission != Permission::Granted {
            ui.add_space(space::XS);
            ui.horizontal(|ui| {
                if row.permission == Permission::Denied {
                    if ui
                        .add(widgets::primary_button(
                            t,
                            &app.t("permission-open-settings"),
                        ))
                        .clicked()
                    {
                        app.send(Command::OpenPrivacyPane(row.pane));
                    }
                } else {
                    if ui
                        .add(widgets::primary_button(t, &app.t("permission-allow")))
                        .clicked()
                    {
                        app.send(row.request.clone());
                    }
                    if ui
                        .add(widgets::secondary_button(
                            t,
                            &app.t("permission-open-settings"),
                        ))
                        .clicked()
                    {
                        app.send(Command::OpenPrivacyPane(row.pane));
                    }
                }
            });
            if row.pane == PrivacyPaneId::Accessibility && row.permission == Permission::Denied {
                super::accessibility_denied_help(ui, app, t);
            }
        }
    });
}

fn model_step(ui: &mut Ui, app: &CraftApp, t: &Tokens) {
    let model = app.state.model.clone();
    widgets::card(ui, t, |ui| {
        ui.label(app.t("onboarding-model-intro"));
        ui.label(widgets::muted(t, app.t("onboarding-model-size")));
        ui.add_space(space::S);
        match &model {
            ModelState::Downloading { downloaded, total } => {
                widgets::progress_bar(ui, t, progress_fraction(*downloaded, *total));
                ui.label(
                    RichText::new(model_status_text(app, &model))
                        .size(size::SMALL)
                        .color(t.text_muted),
                );
                if ui
                    .add(widgets::secondary_button(t, &app.t("common-cancel")))
                    .clicked()
                {
                    app.send(Command::CancelModelDownload);
                }
            }
            ModelState::Failed(failure) => {
                ui.label(widgets::error_text(t, model_failure_text(app, failure)));
                if ui
                    .add(widgets::primary_button(t, &app.t("common-retry")))
                    .clicked()
                {
                    app.send(Command::StartModelDownload);
                }
            }
            ModelState::Missing => {
                ui.label(model_status_text(app, &model));
                if ui
                    .add(widgets::primary_button(t, &app.t("model-download")))
                    .clicked()
                {
                    app.send(Command::StartModelDownload);
                }
            }
            _ => {
                ui.label(model_status_text(app, &model));
            }
        }
    });
}

impl OnboardingView {
    /// Jumps to a step (used by the development snapshot tour).
    pub fn set_step(&mut self, step: usize) {
        self.step = step;
        self.auto_started = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::app::ModelFailure;

    #[test]
    fn next_rules() {
        assert!(can_advance(0, &ModelState::Missing));
        assert!(!can_advance(1, &ModelState::Loading));
        assert!(!can_advance(1, &ModelState::Failed(ModelFailure::Offline)));
        assert!(can_advance(1, &ModelState::Ready));
        assert!(!can_advance(2, &ModelState::Ready));
    }
}
