//! General: language, theme, updates, About.

use cv_domain::app::Command;
use cv_domain::settings::{Theme, UiLanguage};
use egui::{CollapsingHeader, RichText, Ui};

use super::choices::public_url;
use super::{ABOUT_PUBLIC_URL, SettingsView, licences, toggle};
use crate::app::CraftApp;
use crate::format::format_local;
use crate::theme::{self, Tokens, size, space};
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    user_name(ui, app, view, t);
    appearance(ui, app, t);
    login_item(ui, app, t);
    let label = app.t("settings-show-in-dock");
    toggle(
        ui,
        app,
        &label,
        |s| s.show_in_dock,
        |s, v| {
            s.show_in_dock = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-show-in-dock-hint"));
    widgets::section_header(ui, t, &app.t("settings-updates"));
    updates(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-diagnostic"));
    super::diagnostic::show(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-about"));
    about(ui, app, view, t);
}

/// First name, used instead of "Me" in meetings and given to the AI.
fn user_name(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let current = app.settings.user_name.clone();
    let label = app.t("settings-user-name");
    let hint = app.t("settings-user-name-hint");
    let help = app.t("settings-user-name-help");
    let typed = widgets::form_row(ui, t, &label, Some(&help), |ui, id| {
        let (response, done) =
            super::text_field(ui, &mut view.buffers, "user_name", &current, &hint);
        response.labelled_by(id);
        done
    });
    if let Some(name) = typed {
        app.edit_settings(|s| s.user_name = name.trim().to_owned());
    }
}

fn appearance(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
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
    let scales: Vec<(cv_domain::settings::UiScale, String)> = cv_domain::settings::UiScale::ALL
        .into_iter()
        .map(|s| {
            let key = match s {
                cv_domain::settings::UiScale::Small => "settings-ui-scale-small",
                cv_domain::settings::UiScale::Medium => "settings-ui-scale-medium",
                cv_domain::settings::UiScale::Large => "settings-ui-scale-large",
                cv_domain::settings::UiScale::ExtraLarge => "settings-ui-scale-xl",
            };
            (s, app.t(key))
        })
        .collect();
    let scale_label = app.t("settings-ui-scale");
    let scale_hint = app.t("settings-ui-scale-hint");
    let current_scale = app.settings.ui_scale;
    let (language_label, theme_label) = (app.t("settings-language"), app.t("settings-theme"));
    let (current_language, current_theme) = (app.settings.ui_language, app.settings.theme);
    let new_language = widgets::form_row(ui, t, &language_label, None, |ui, _| {
        widgets::dropdown(
            ui,
            "settings-language",
            &language_label,
            &current_language,
            &languages,
        )
    });
    let new_theme = widgets::form_row(ui, t, &theme_label, None, |ui, _| {
        widgets::dropdown(ui, "settings-theme", &theme_label, &current_theme, &themes)
    });
    let new_scale = widgets::form_row(ui, t, &scale_label, Some(&scale_hint), |ui, _| {
        widgets::dropdown(
            ui,
            "settings-ui-scale",
            &scale_label,
            &current_scale,
            &scales,
        )
    });
    if let Some(scale) = new_scale {
        app.edit_settings(|s| s.ui_scale = scale);
    }
    if let Some(language) = new_language {
        app.edit_settings(|s| s.ui_language = language);
    }
    if let Some(theme) = new_theme {
        app.edit_settings(|s| s.theme = theme);
    }
}

/// "Open at login", managed by macOS (Login Items): the state is read from the system.
fn login_item(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    use cv_platform_macos::login_item;
    ui.add_space(space::S);
    let mut on = login_item::is_enabled() || login_item::needs_approval();
    let label = app.t("settings-open-at-login");
    if widgets::switch(ui, t, &mut on, &label).changed() && login_item::set_enabled(on).is_err() {
        app.notice = Some(app.t("settings-open-at-login-failed"));
    }
    if login_item::needs_approval() {
        ui.label(widgets::small_muted(
            t,
            app.t("settings-open-at-login-approve"),
        ));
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
        ui.horizontal_wrapped(|ui| {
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
                .font(egui::FontId::new(size::BRAND, theme::serif()))
                .color(t.ink),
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
