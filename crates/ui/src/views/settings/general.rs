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
    widgets::section_header(ui, t, &app.t("settings-updates"));
    updates(ui, app, t);
    super::backup::show(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-folders"));
    folders(ui, app, t);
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

/// Shortcuts to the folders where VoiceCraft keeps its files (opened in the Finder).
fn folders(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let paths = app.shared.paths.clone();
    let rows = [
        (
            "settings-folder-data",
            "settings-folder-data-hint",
            paths.root().to_path_buf(),
        ),
        (
            "settings-folder-models",
            "settings-folder-models-hint",
            paths.models(),
        ),
        (
            "settings-folder-backups",
            "settings-folder-backups-hint",
            paths.backups(),
        ),
        (
            "settings-folder-failed",
            "settings-folder-failed-hint",
            paths.failed_dictations(),
        ),
    ];
    widgets::card(ui, t, |ui| {
        for (index, (name, hint, path)) in rows.into_iter().enumerate() {
            if index > 0 {
                ui.add_space(space::S);
            }
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 150.0).max(160.0));
                    ui.label(
                        egui::RichText::new(app.t(name))
                            .family(crate::theme::semibold())
                            .color(t.ink),
                    );
                    ui.add(egui::Label::new(widgets::small_muted(t, app.t(hint))).wrap());
                });
                if ui
                    .add(
                        widgets::secondary_button(t, &app.t("settings-folder-open"))
                            .small()
                            .icon(crate::icons::Icon::Window),
                    )
                    .on_hover_text(path.to_string_lossy())
                    .clicked()
                {
                    cv_platform_macos::shell::open_folder(&path);
                }
            });
        }
    });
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
