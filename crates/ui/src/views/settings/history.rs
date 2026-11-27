//! History: enable, retention, delete everything.

use cv_domain::settings::Retention;
use egui::{Grid, Id, Ui};

use super::{SettingsView, toggle};
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::widgets::{self, ConfirmText};

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let label = app.t("settings-history-enabled");
    toggle(
        ui,
        app,
        &label,
        |s| s.history.enabled,
        |s, v| s.history.enabled = v,
    );
    ui.add_space(space::S);

    let options = [
        (Retention::Forever, app.t("settings-retention-forever")),
        (Retention::Last100, app.t("settings-retention-last-100")),
        (Retention::Days3, app.t("settings-retention-3-days")),
        (Retention::Weeks2, app.t("settings-retention-2-weeks")),
        (Retention::Months3, app.t("settings-retention-3-months")),
    ];
    let label = app.t("settings-retention");
    let current = app.settings.history.retention;
    let chosen = Grid::new("settings-history-grid")
        .num_columns(2)
        .spacing([space::L, space::S])
        .show(ui, |ui| {
            widgets::form_row(ui, &label, |ui, _| {
                widgets::dropdown(ui, "settings-retention", &label, &current, &options)
            })
        })
        .inner;
    if let Some(retention) = chosen {
        app.edit_settings(|s| s.history.retention = retention);
    }

    ui.add_space(space::L);
    if ui
        .add(widgets::danger_button(t, &app.t("history-delete-all")))
        .clicked()
    {
        view.confirm_delete_history = true;
    }
    if view.confirm_delete_history {
        let text = ConfirmText {
            title: &app.t("history-confirm-all-title"),
            body: &app.t("history-confirm-all-body"),
            confirm: &app.t("common-delete"),
            cancel: &app.t("common-cancel"),
        };
        if let Some(confirmed) =
            widgets::confirm_modal(ui.ctx(), t, Id::unique("settings-history-confirm"), &text)
        {
            view.confirm_delete_history = false;
            if confirmed {
                match app.shared.storage.delete_all_history() {
                    Ok(_) => app.history.request_reload(),
                    Err(_) => app.notice = Some(app.t("common-error-generic")),
                }
            }
        }
    }
}
