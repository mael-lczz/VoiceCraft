//! Home: status card and recent dictations.

use cv_domain::app::{Command, ModelState, Permission, PrivacyPaneId};
use cv_storage::HistoryEntry;
use egui::{Align, Layout, ScrollArea, Ui};

use super::{model_status_text, permission_text};
use crate::app::CraftApp;
use crate::format::{format_hotkey, format_local};
use crate::theme::{self, CONTROL_HEIGHT, Tokens, space};
use crate::widgets;

const RECENT_COUNT: usize = 5;

#[derive(Default)]
pub struct HomeView {
    recent: Vec<HistoryEntry>,
    loaded_version: Option<u64>,
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.home);
    view.ui(ui, app);
    app.home = view;
}

impl HomeView {
    fn reload(&mut self, app: &mut CraftApp) {
        match app.shared.storage.list_history(None, RECENT_COUNT, 0) {
            Ok(rows) => self.recent = rows,
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        self.loaded_version = Some(app.state.data_version);
    }

    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        if self.loaded_version != Some(app.state.data_version) {
            self.reload(app);
        }
        widgets::page_title(ui, &t, &app.t("nav-home"));
        ScrollArea::vertical()
            .id_salt("home-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(space::S);
                status_card(ui, app, &t);
                widgets::section_header(ui, &t, &app.t("home-recent"));
                if self.recent.is_empty() {
                    widgets::empty_state(ui, &t, &app.t("home-recent-empty"), None);
                }
                for entry in &self.recent {
                    recent_row(ui, app, &t, entry);
                }
            });
    }
}

fn row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_min_height(CONTROL_HEIGHT);
        add(ui)
    })
    .inner
}

fn status_card(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let model = app.state.model.clone();
    let mic = app.state.mic_permission;
    let accessibility = app.state.accessibility_permission;
    let shortcut = format_hotkey(&app.settings.dictation.hotkey);
    widgets::card(ui, t, |ui| {
        row(ui, |ui| {
            ui.label(widgets::muted(t, app.t("home-model")));
            ui.label(model_status_text(app, &model));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (label, command, primary) = match &model {
                    ModelState::Missing => {
                        (app.t("model-download"), Command::StartModelDownload, true)
                    }
                    ModelState::Failed(_) => {
                        (app.t("common-retry"), Command::StartModelDownload, true)
                    }
                    ModelState::Downloading { .. } => {
                        (app.t("common-cancel"), Command::CancelModelDownload, false)
                    }
                    _ => return,
                };
                let button = if primary {
                    widgets::primary_button(t, &label)
                } else {
                    widgets::secondary_button(t, &label)
                };
                if ui.add(button).clicked() {
                    app.send(command);
                }
            });
        });
        row(ui, |ui| {
            ui.label(widgets::muted(t, app.t("home-shortcut")));
            ui.label(egui::RichText::new(shortcut).family(theme::semibold()));
        });
        if mic != Permission::Granted {
            permission_problem(
                ui,
                app,
                t,
                &app.t("home-mic-problem"),
                mic,
                Command::RequestMicrophone,
                PrivacyPaneId::Microphone,
            );
        }
        if accessibility != Permission::Granted {
            permission_problem(
                ui,
                app,
                t,
                &app.t("home-accessibility-problem"),
                accessibility,
                Command::RequestAccessibility,
                PrivacyPaneId::Accessibility,
            );
            if accessibility == Permission::Denied {
                crate::views::accessibility_denied_help(ui, app, t);
            }
        }
    });
}

/// A permission problem with its fix button (request first, System Settings once denied).
fn permission_problem(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    text: &str,
    permission: Permission,
    request: Command,
    pane: PrivacyPaneId,
) {
    row(ui, |ui| {
        ui.label(widgets::error_text(t, text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if permission == Permission::Denied {
                if ui
                    .add(widgets::secondary_button(
                        t,
                        &app.t("permission-open-settings"),
                    ))
                    .clicked()
                {
                    app.send(Command::OpenPrivacyPane(pane));
                }
            } else if ui
                .add(widgets::primary_button(t, &app.t("permission-allow")))
                .clicked()
            {
                app.send(request);
            }
            ui.label(widgets::small_muted(t, permission_text(app, permission)));
        });
    });
}

fn recent_row(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, entry: &HistoryEntry) {
    ui.push_id(entry.id.0, |ui| {
        widgets::card(ui, t, |ui| {
            row(ui, |ui| {
                ui.label(widgets::small_muted(
                    t,
                    format_local(entry.created_at_ms, &app.t("datetime-format")),
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if app.is_copied(ui.ctx(), entry.id.0) {
                        app.t("common-copied")
                    } else {
                        app.t("common-copy")
                    };
                    if ui.add(widgets::secondary_button(t, &label)).clicked() {
                        app.copy_text(ui.ctx(), entry.id.0, &entry.text);
                    }
                });
            });
            ui.add(egui::Label::new(widgets::two_lines(&entry.text, t.text)).selectable(false));
        });
    });
}
