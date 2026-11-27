//! Settings section (placeholder in this pass).

use egui::Ui;

use crate::app::CraftApp;
use crate::theme;
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let t = theme::tokens(ui.ctx());
    widgets::page_title(ui, &t, &app.t("nav-settings"));
    ui.label(widgets::muted(
        &t,
        app.t_args("app-version", &[("version", app.shared.app_version.into())]),
    ));
    widgets::empty_state(
        ui,
        &t,
        &app.t("placeholder-title"),
        Some(&app.t("placeholder-body")),
    );
}
