//! My data: everything VoiceCraft keeps on this Mac and what can be done with it — dictation
//! history, meeting audio, backup and restore, and the folders where files live.

use egui::Ui;

use super::SettingsView;
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    ui.add(egui::Label::new(widgets::muted(t, app.t("settings-data-intro"))).wrap());
    widgets::section_header(ui, t, &app.t("settings-data-history"));
    super::history::show(ui, app, view, t);
    super::audio::show(ui, app, view, t);
    super::backup::show(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-folders"));
    folders(ui, app, t);
    ui.add_space(space::L);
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
