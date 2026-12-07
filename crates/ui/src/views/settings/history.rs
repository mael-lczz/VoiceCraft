//! History: enable, retention, delete everything.

use cv_domain::settings::Retention;
use egui::{Id, Ui};

use super::{SettingsView, export, toggle};
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let label = app.t("settings-history-enabled");
    toggle(
        ui,
        app,
        &label,
        |s| s.history.enabled,
        |s, v| s.history.enabled = v,
    );

    let options = [
        (Retention::Forever, app.t("settings-retention-forever")),
        (Retention::Last100, app.t("settings-retention-last-100")),
        (Retention::Days3, app.t("settings-retention-3-days")),
        (Retention::Weeks2, app.t("settings-retention-2-weeks")),
        (Retention::Months3, app.t("settings-retention-3-months")),
    ];
    let label = app.t("settings-retention");
    let current = app.settings.history.retention;
    let chosen = widgets::form_row(ui, t, &label, None, |ui, _| {
        widgets::dropdown(ui, "settings-retention", &label, &current, &options)
    });
    if let Some(retention) = chosen {
        app.edit_settings(|s| s.history.retention = retention);
    }

    ui.add_space(space::L);
    export_buttons(ui, app, t);
    ui.add_space(space::L);
    if ui
        .add(
            widgets::danger_button(t, &app.t("history-delete-all")).icon(crate::icons::Icon::Trash),
        )
        .clicked()
    {
        view.confirm_delete_history = true;
    }
    if view.confirm_delete_history {
        let title = app.t("history-confirm-all-title");
        let body = app.t("history-confirm-all-body");
        let id = Id::unique("settings-history-confirm");
        if let Some(decision) = crate::views::confirm_deletion(ui.ctx(), app, t, id, &title, &body)
        {
            view.confirm_delete_history = false;
            if let Some(keep_stats) = decision {
                match app.shared.storage.delete_all_history(keep_stats) {
                    Ok(_) => {
                        app.history.request_reload();
                        app.data_changed();
                    }
                    Err(_) => app.notice = Some(app.t("common-error-generic")),
                }
            }
        }
    }
}

/// File format of an export.
#[derive(Clone, Copy)]
enum Format {
    Json,
    Markdown,
}

fn export_buttons(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    ui.horizontal_wrapped(|ui| {
        let json = widgets::secondary_button(t, &app.t("history-export-json"))
            .icon(crate::icons::Icon::Download);
        if ui.add(json).clicked() {
            export(app, Format::Json);
        }
        let markdown = widgets::secondary_button(t, &app.t("history-export-markdown"))
            .icon(crate::icons::Icon::Download);
        if ui.add(markdown).clicked() {
            export(app, Format::Markdown);
        }
    });
}

fn export(app: &mut CraftApp, format: Format) {
    let entries = match app.shared.storage.list_all_history() {
        Ok(entries) => entries,
        Err(_) => {
            app.notice = Some(app.t("common-error-generic"));
            return;
        }
    };
    let (name, content) = match format {
        Format::Json => (
            "voicecraft-history.json",
            export::history_json_local(&entries, chrono::Utc::now().timestamp_millis()),
        ),
        Format::Markdown => {
            let title = app.t("history-export-title");
            let pattern = app.t("datetime-format");
            let labels = export::MarkdownLabels {
                title: &title,
                date_pattern: &pattern,
            };
            (
                "voicecraft-history.md",
                export::history_markdown_local(&entries, &labels),
            )
        }
    };
    let Some(path) =
        cv_platform_macos::shell::choose_save_path(&app.t("history-export-panel"), name)
    else {
        return;
    };
    app.notice = Some(match std::fs::write(&path, content) {
        Ok(()) => app.t("history-export-done"),
        Err(_) => app.t("history-export-failed"),
    });
}
