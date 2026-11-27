//! General: language, theme, updates, About.

use cv_domain::app::Command;
use cv_domain::settings::{Theme, UiLanguage};
use egui::{CollapsingHeader, Grid, RichText, Ui};

use super::choices::public_url;
use super::{ABOUT_PUBLIC_URL, SettingsView, licences, toggle};
use crate::app::CraftApp;
use crate::format::format_local;
use crate::theme::{self, Tokens, size, space};
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    appearance(ui, app);
    widgets::section_header(ui, t, &app.t("settings-updates"));
    updates(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-about"));
    about(ui, app, view, t);
}

fn appearance(ui: &mut Ui, app: &mut CraftApp) {
    let languages = [
        (UiLanguage::System, app.t("settings-option-system")),
        (UiLanguage::En, app.t("settings-ui-language-en")),
        (UiLanguage::Fr, app.t("settings-ui-language-fr")),
    ];
    let themes = [
        (Theme::System, app.t("settings-option-system")),
        (Theme::Light, app.t("settings-theme-light")),
        (Theme::Dark, app.t("settings-theme-dark")),
    ];
    let (language_label, theme_label) = (app.t("settings-language"), app.t("settings-theme"));
    let (current_language, current_theme) = (app.settings.ui_language, app.settings.theme);
    let (new_language, new_theme) = Grid::new("settings-general-grid")
        .num_columns(2)
        .spacing([space::L, space::S])
        .show(ui, |ui| {
            let language = widgets::form_row(ui, &language_label, |ui, _| {
                widgets::dropdown(
                    ui,
                    "settings-language",
                    &language_label,
                    &current_language,
                    &languages,
                )
            });
            let theme = widgets::form_row(ui, &theme_label, |ui, _| {
                widgets::dropdown(ui, "settings-theme", &theme_label, &current_theme, &themes)
            });
            (language, theme)
        })
        .inner;
    if let Some(language) = new_language {
        app.edit_settings(|s| s.ui_language = language);
    }
    if let Some(theme) = new_theme {
        app.edit_settings(|s| s.theme = theme);
    }
}

fn updates(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    widgets::card(ui, t, |ui| {
        let auto_check = app.t("settings-updates-auto-check");
        toggle(
            ui,
            app,
            &auto_check,
            |s| s.updates.auto_check,
            |s, v| {
                s.updates.auto_check = v;
            },
        );
        let auto_install = app.t("settings-updates-auto-install");
        toggle(
            ui,
            app,
            &auto_install,
            |s| s.updates.auto_install,
            |s, v| {
                s.updates.auto_install = v;
            },
        );
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            let checking = app.state.update.checking;
            let label = if checking {
                app.t("settings-updates-checking")
            } else {
                app.t("settings-updates-check-now")
            };
            if ui
                .add_enabled(!checking, widgets::secondary_button(t, &label))
                .clicked()
            {
                app.send(Command::CheckForUpdates);
            }
            let last = match app.state.update.last_check_ms {
                Some(ms) => format_local(
                    i64::try_from(ms).unwrap_or(i64::MAX),
                    &app.t("datetime-format"),
                ),
                None => app.t("settings-updates-never"),
            };
            ui.label(widgets::muted(
                t,
                app.t_args("settings-updates-last-checked", &[("date", last.into())]),
            ));
        });
        ui.label(widgets::muted(
            t,
            app.t_args(
                "settings-updates-installed",
                &[("version", app.shared.app_version.into())],
            ),
        ));
        if app.state.update.waiting_for_idle {
            ui.label(app.t("settings-updates-waiting"));
        }
    });
}

fn about(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    widgets::card(ui, t, |ui| {
        ui.label(
            RichText::new(app.t("app-name"))
                .size(size::HEADING)
                .family(theme::semibold())
                .color(t.text),
        );
        ui.label(widgets::muted(
            t,
            app.t_args("app-version", &[("version", app.shared.app_version.into())]),
        ));
        ui.label(app.t("app-tagline"));
        if let Some(url) = public_url(ABOUT_PUBLIC_URL) {
            ui.hyperlink_to(url, url);
        }
        ui.add_space(space::S);
        CollapsingHeader::new(app.t("settings-licences"))
            .id_salt("settings-licences")
            .show(ui, |ui| {
                let lines = view.licences.get_or_insert_with(licences::embedded);
                licences::show_lines(ui, t, lines);
            });
    });
}
