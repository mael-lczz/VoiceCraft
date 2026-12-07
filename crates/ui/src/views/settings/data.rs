//! My data: everything VoiceCraft keeps on this Mac and what can be done with it — dictation
//! history, statistics, meeting audio, backup and restore, and the folders where files live.

use cv_domain::DeletedStats;
use egui::{Id, Ui};

use super::SettingsView;
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    ui.add(egui::Label::new(widgets::muted(t, app.t("settings-data-intro"))).wrap());
    widgets::section_header(ui, t, &app.t("settings-data-history"));
    super::history::show(ui, app, view, t);
    widgets::section_header(ui, t, &app.t("settings-data-stats"));
    stats(ui, app, view, t);
    super::audio::show(ui, app, view, t);
    super::backup::show(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-folders"));
    folders(ui, app, t);
    ui.add_space(space::L);
}

/// What happens to the statistics of deleted items, and "Reset my statistics".
fn stats(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let options = [
        (DeletedStats::Ask, app.t("settings-deleted-stats-ask")),
        (DeletedStats::Keep, app.t("settings-deleted-stats-keep")),
        (DeletedStats::Erase, app.t("settings-deleted-stats-erase")),
    ];
    let label = app.t("settings-deleted-stats");
    let hint = app.t("settings-deleted-stats-hint");
    let current = app.settings.history.deleted_stats;
    let chosen = widgets::form_row(ui, t, &label, Some(&hint), |ui, _| {
        widgets::dropdown(ui, "settings-deleted-stats", &label, &current, &options)
    });
    if let Some(choice) = chosen {
        app.edit_settings(|s| s.history.deleted_stats = choice);
    }
    ui.add_space(space::M);
    if ui
        .add(
            widgets::danger_button(t, &app.t("settings-reset-stats"))
                .icon(crate::icons::Icon::Trash),
        )
        .clicked()
    {
        view.confirm_reset_stats = true;
    }
    if view.confirm_reset_stats {
        let text = widgets::ConfirmText {
            title: &app.t("settings-reset-stats-title"),
            body: &app.t("settings-reset-stats-body"),
            confirm: &app.t("settings-reset-stats-confirm"),
            cancel: &app.t("common-cancel"),
        };
        if let Some(confirmed) =
            widgets::confirm_modal(ui.ctx(), t, Id::unique("settings-reset-stats"), &text)
        {
            view.confirm_reset_stats = false;
            if confirmed {
                let now = chrono::Utc::now().timestamp_millis();
                match app.shared.storage.reset_stats(now) {
                    Ok(()) => {
                        app.data_changed();
                        app.notice = Some(app.t("settings-reset-stats-done"));
                    }
                    Err(_) => app.notice = Some(app.t("common-error-generic")),
                }
            }
        }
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
            "settings-folder-audio",
            "settings-folder-audio-hint",
            paths.root().join("meeting-audio"),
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
