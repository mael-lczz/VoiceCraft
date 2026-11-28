//! Onboarding: first name, permissions, model download, first dictation.

use cv_domain::app::{Command, ModelState, Permission, PrivacyPaneId};
use egui::{Align, CornerRadius, Layout, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};

use super::{model_failure_text, model_status_text, permission_tag, permission_text};
use crate::app::{CraftApp, Section};
use crate::format::{hotkey_keys, progress_fraction};
use crate::theme::{self, Tokens, radius, size, space};
use crate::widgets;

const STEPS: usize = 4;
const STEP_NAME: usize = 0;
const STEP_MODEL: usize = 2;

#[derive(Default)]
pub struct OnboardingView {
    step: usize,
    try_text: String,
    auto_started: bool,
    focus_try: bool,
    /// First name being typed (saved when leaving the first step).
    name: Option<String>,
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
        0 | 1 => true,
        STEP_MODEL => *model == ModelState::Ready,
        _ => false,
    }
}

impl OnboardingView {
    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        self.step_indicator(ui, app, &t);
        ui.add_space(space::S);
        let title_key = match self.step {
            STEP_NAME => app.t("title-onboarding-name"),
            1 => app.t("title-onboarding-permissions"),
            STEP_MODEL => app.t("title-onboarding-model"),
            _ => app.t("title-onboarding-try"),
        };
        widgets::page_title(ui, &t, &title_key);
        ui.add_space(space::S);

        // Start the download when the model step is reached and the model is missing.
        if self.step == STEP_MODEL && app.state.model == ModelState::Missing && !self.auto_started {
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
                        STEP_NAME => self.name_step(ui, app, &t),
                        1 => permissions_step(ui, app, &t),
                        STEP_MODEL => model_step(ui, app, &t),
                        _ => self.try_step(ui, app, &t),
                    });
            });
        });
    }

    /// Three small pills (the current one is violet and longer) and the step counter.
    fn step_indicator(&self, ui: &mut Ui, app: &CraftApp, t: &Tokens) {
        let names = [
            app.t("onboarding-step-name"),
            app.t("onboarding-step-permissions"),
            app.t("onboarding-step-model"),
            app.t("onboarding-step-try"),
        ];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS + 2.0;
            for (index, name) in names.iter().enumerate() {
                let current = index == self.step;
                let width = if current { 36.0 } else { 18.0 };
                let (rect, response) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
                let label = format!("{} {}", index + 1, name);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Tab, true, current, &label)
                });
                let fill = if current { t.violet } else { t.line };
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(radius::PILL), fill);
            }
            ui.add_space(space::S);
            ui.label(widgets::small_muted(
                t,
                app.t_args(
                    "onboarding-step-of",
                    &[("current", (self.step + 1).into()), ("total", STEPS.into())],
                ),
            ));
            ui.label(widgets::small_muted(t, "·"));
            ui.label(widgets::small_muted(t, &names[self.step.min(STEPS - 1)]));
        });
    }

    fn footer(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
        ui.horizontal(|ui| {
            ui.set_min_height(theme::LARGE_CONTROL_HEIGHT);
            if ui
                .add_enabled(
                    self.step > 0,
                    widgets::secondary_button(t, &app.t("onboarding-back")).large(),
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
                            widgets::primary_button(t, &app.t("onboarding-next")).large(),
                        )
                        .clicked()
                    {
                        if self.step == STEP_NAME
                            && let Some(name) = self.name.take()
                        {
                            app.edit_settings(|s| s.user_name = name.trim().to_owned());
                        }
                        self.step += 1;
                        self.focus_try = self.step + 1 == STEPS;
                    }
                } else if ui
                    .add(widgets::primary_button(t, &app.t("onboarding-finish")).large())
                    .clicked()
                {
                    app.edit_settings(|s| s.onboarding_done = true);
                    app.onboarding_forced = false;
                    app.section = Section::Home;
                }
            });
        });
    }

    /// Optional first name, shown instead of "Me" in meetings and given to the AI.
    fn name_step(&mut self, ui: &mut Ui, app: &CraftApp, t: &Tokens) {
        let name = self
            .name
            .get_or_insert_with(|| app.settings.user_name.clone());
        widgets::card(ui, t, |ui| {
            ui.label(app.t("onboarding-name-intro"));
            ui.add_space(space::S);
            let response = ui.add(
                TextEdit::singleline(name)
                    .hint_text(app.t("settings-user-name-hint"))
                    .desired_width(320.0)
                    .min_size(vec2(0.0, theme::CONTROL_HEIGHT)),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::TextInput, true, app.t("settings-user-name"))
            });
            ui.add_space(space::XS);
            ui.label(widgets::small_muted(t, app.t("onboarding-name-note")));
        });
    }

    fn try_step(&mut self, ui: &mut Ui, app: &CraftApp, t: &Tokens) {
        widgets::card(ui, t, |ui| {
            let keys = hotkey_keys(&app.i18n, &app.settings.dictation.hotkey);
            widgets::keycaps(ui, t, &keys, widgets::KeycapSize::Large);
            ui.add_space(space::XS);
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
    permission_row(
        ui,
        app,
        t,
        &PermissionRow {
            name: app.t("permission-system-audio-name"),
            why: app.t("permission-system-audio-why"),
            permission: app.state.system_audio_permission,
            request: Command::RequestSystemAudio,
            pane: PrivacyPaneId::AudioCapture,
        },
    );
    if mic != Permission::Granted || accessibility != Permission::Granted {
        ui.add_space(space::S);
        widgets::card_filled(ui, t, t.sun, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(app.t("onboarding-permissions-warning")).color(t.ink),
                )
                .wrap(),
            );
        });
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
        ui.label(
            RichText::new(&row.name)
                .size(size::HEADING)
                .family(theme::semibold()),
        );
        ui.add_space(space::XS);
        widgets::tag(
            ui,
            t,
            &permission_text(app, row.permission),
            permission_tag(row.permission),
        );
        ui.add_space(space::XS);
        ui.label(widgets::muted(t, &row.why));
        if row.permission != Permission::Granted {
            ui.add_space(space::XS);
            ui.horizontal_wrapped(|ui| {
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
                        .color(t.muted),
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
                    .add(
                        widgets::primary_button(t, &app.t("common-retry"))
                            .icon(crate::icons::Icon::Refresh),
                    )
                    .clicked()
                {
                    app.send(Command::StartModelDownload);
                }
            }
            ModelState::Missing => {
                ui.label(model_status_text(app, &model));
                if ui
                    .add(
                        widgets::primary_button(t, &app.t("model-download"))
                            .icon(crate::icons::Icon::Download),
                    )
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
        assert!(can_advance(1, &ModelState::Missing));
        assert!(!can_advance(2, &ModelState::Loading));
        assert!(!can_advance(2, &ModelState::Failed(ModelFailure::Offline)));
        assert!(can_advance(2, &ModelState::Ready));
        assert!(!can_advance(3, &ModelState::Ready));
    }
}
