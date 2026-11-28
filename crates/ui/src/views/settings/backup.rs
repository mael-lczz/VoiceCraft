//! Backup: save all VoiceCraft data in one file, or restore it (to move to another Mac).

use std::path::PathBuf;

use cv_domain::app::Command;
use cv_storage::{BackupInfo, StorageError};
use egui::{Id, Ui};

use crate::app::CraftApp;
use crate::format::{format_local, num};
use crate::theme::{Tokens, space};
use crate::widgets::{self, ConfirmText};

/// A backup file chosen by the user and waiting for confirmation.
#[derive(Clone)]
struct Pending {
    path: PathBuf,
    info: BackupInfo,
}

/// Shows the "Backup" section (header included).
pub fn show(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    widgets::section_header(ui, t, &app.t("settings-backup"));
    let state_id = Id::unique("settings-backup-pending");
    widgets::card(ui, t, |ui| {
        ui.add(egui::Label::new(widgets::muted(t, app.t("settings-backup-intro"))).wrap());
        ui.add_space(space::S);
        ui.add(egui::Label::new(widgets::small_muted(t, app.t("settings-backup-included"))).wrap());
        ui.add(egui::Label::new(widgets::small_muted(t, app.t("settings-backup-excluded"))).wrap());
        ui.add_space(space::M);
        ui.horizontal_wrapped(|ui| {
            let save = widgets::secondary_button(t, &app.t("settings-backup-save"))
                .icon(crate::icons::Icon::Download);
            if ui.add(save).clicked() {
                save_backup(app);
            }
            let restore = widgets::secondary_button(t, &app.t("settings-backup-restore"));
            if ui.add(restore).clicked()
                && let Some(path) = pick_backup_file(&app.t("settings-backup-restore-panel"))
            {
                match cv_storage::inspect_backup(&path) {
                    Ok(info) => ui.ctx().data_mut(|d| {
                        d.insert_temp(state_id, Some(Pending { path, info }));
                    }),
                    Err(e) => app.notice = Some(app.t(inspect_error_key(&e))),
                }
            }
        });
    });
    confirm_restore(ui, app, t, state_id);
}

/// Message key for a backup file that cannot be used.
fn inspect_error_key(e: &StorageError) -> &'static str {
    match e {
        StorageError::NewerSchema { .. } => "settings-backup-newer",
        _ => "settings-backup-invalid",
    }
}

/// Asks the user for a backup file to restore.
/// The "Open" dialog, limited to VoiceCraft backup files.
fn pick_backup_file(title: &str) -> Option<PathBuf> {
    cv_platform_macos::shell::choose_file(title, &["voicecraft"])
}

fn today() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0);
    format_local(now, "%Y-%m-%d")
}

fn save_backup(app: &mut CraftApp) {
    let name = format!("VoiceCraft-backup-{}.voicecraft", today());
    let Some(dest) =
        cv_platform_macos::shell::choose_save_path(&app.t("settings-backup-save-panel"), &name)
    else {
        return;
    };
    let result = cv_storage::create_backup(&app.shared.storage, &app.shared.paths, &dest);
    app.notice = Some(match result {
        Ok(_) => app.t("settings-backup-done"),
        Err(_) => app.t("settings-backup-failed"),
    });
}

fn confirm_restore(ui: &Ui, app: &mut CraftApp, t: &Tokens, state_id: Id) {
    let pending: Option<Pending> = ui
        .ctx()
        .data(|d| d.get_temp::<Option<Pending>>(state_id))
        .flatten();
    let Some(pending) = pending else { return };
    let body = app.t_args(
        "settings-backup-confirm-body",
        &[
            ("meetings", num(pending.info.meetings)),
            ("history", num(pending.info.history)),
            (
                "date",
                format_local(pending.info.created_at, &app.t("datetime-format")).into(),
            ),
        ],
    );
    let text = ConfirmText {
        title: &app.t("settings-backup-confirm-title"),
        body: &body,
        confirm: &app.t("settings-backup-confirm-yes"),
        cancel: &app.t("common-cancel"),
    };
    let Some(confirmed) = widgets::confirm_modal(ui.ctx(), t, Id::unique("backup-restore"), &text)
    else {
        return;
    };
    ui.ctx()
        .data_mut(|d| d.insert_temp(state_id, None::<Pending>));
    if !confirmed {
        return;
    }
    match cv_storage::restore_backup(&app.shared.paths, &pending.path) {
        Ok(()) => app.send(Command::Relaunch),
        Err(e) => app.notice = Some(app.t(restore_error_key(&e))),
    }
}

fn restore_error_key(e: &StorageError) -> &'static str {
    match e {
        StorageError::NewerSchema { .. } => "settings-backup-newer",
        _ => "settings-backup-restore-failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_keys() {
        let newer = StorageError::NewerSchema {
            found: 9,
            supported: 4,
        };
        assert_eq!(inspect_error_key(&newer), "settings-backup-newer");
        assert_eq!(
            inspect_error_key(&StorageError::Poisoned),
            "settings-backup-invalid"
        );
        assert_eq!(
            restore_error_key(&StorageError::Poisoned),
            "settings-backup-restore-failed"
        );
    }
}
