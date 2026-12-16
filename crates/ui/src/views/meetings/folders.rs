//! Folders of meetings in the list: the filter at the top, creating, renaming and deleting a
//! folder, and "Move to…" for the selected meetings.

use cv_domain::{FolderId, MeetingId};
use cv_storage::Folder;
use egui::{Id, Modal, TextEdit, Ui};

use crate::app::CraftApp;
use crate::format::num;
use crate::theme::{self, CONTROL_HEIGHT, Tokens, space};
use crate::widgets;

/// Longest folder name kept.
const MAX_NAME_CHARS: usize = 60;

/// The folder dialog being shown.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Dialog {
    /// Name of a new folder; the meetings to put in it once created.
    Create {
        name: String,
        then_move: Vec<MeetingId>,
    },
    Rename {
        id: FolderId,
        name: String,
    },
    Delete {
        id: FolderId,
        name: String,
    },
}

#[derive(Default)]
pub struct FolderBar {
    pub folders: Vec<Folder>,
    loaded_version: Option<u64>,
    /// Folder whose meetings are listed (`None`: all meetings).
    pub filter: Option<FolderId>,
    dialog: Option<Dialog>,
}

impl FolderBar {
    /// Reads the folders again when stored data changed. Returns whether the filter changed
    /// (its folder was deleted).
    pub fn refresh(&mut self, app: &mut CraftApp) -> bool {
        if self.loaded_version == Some(app.state.data_version) {
            return false;
        }
        self.loaded_version = Some(app.state.data_version);
        match app.shared.storage.list_folders() {
            Ok(list) => self.folders = list,
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
        let gone = self
            .filter
            .is_some_and(|id| !self.folders.iter().any(|f| f.id == id));
        if gone {
            self.filter = None;
        }
        gone
    }

    /// Name of a folder, for the tag of a row.
    pub fn name(&self, id: FolderId) -> Option<&str> {
        self.folders
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.name.as_str())
    }

    /// "All · Lectures (4) · Clients (2) · + Folder" and, for the chosen folder, Rename and
    /// Delete. Returns whether the filter changed.
    pub fn show(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens) -> bool {
        let before = self.filter;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(space::S, space::S);
            if !self.folders.is_empty() {
                let mut labels = vec![app.t("meetings-folder-all")];
                labels.extend(
                    self.folders
                        .iter()
                        .map(|f| format!("{} ({})", f.name, f.meetings)),
                );
                let selected = self
                    .filter
                    .and_then(|id| self.folders.iter().position(|f| f.id == id))
                    .map_or(0, |i| i + 1);
                if let Some(index) = widgets::segmented(ui, t, &labels, selected) {
                    self.filter = index.checked_sub(1).map(|i| self.folders[i].id);
                }
            }
            if ui
                .add(
                    widgets::ghost_button(t, &app.t("meetings-folder-new"))
                        .small()
                        .icon(crate::icons::Icon::Plus),
                )
                .clicked()
            {
                self.dialog = Some(Dialog::Create {
                    name: String::new(),
                    then_move: Vec::new(),
                });
            }
            if let Some(folder) = self
                .filter
                .and_then(|id| self.folders.iter().find(|f| f.id == id))
                .cloned()
            {
                if ui
                    .add(widgets::ghost_button(t, &app.t("meetings-folder-rename")).small())
                    .clicked()
                {
                    self.dialog = Some(Dialog::Rename {
                        id: folder.id,
                        name: folder.name.clone(),
                    });
                }
                if ui
                    .add(widgets::ghost_button(t, &app.t("meetings-folder-delete")).small())
                    .clicked()
                {
                    self.dialog = Some(Dialog::Delete {
                        id: folder.id,
                        name: folder.name,
                    });
                }
            }
        });
        ui.add_space(space::XS);
        self.filter != before
    }

    /// "Move to…" menu of the selection bar: each folder, "No folder", "New folder…".
    pub fn move_menu(&mut self, ui: &mut Ui, app: &mut CraftApp, t: &Tokens, ids: &[MeetingId]) {
        let label = app.t_args("meetings-folder-move", &[("count", num(ids.len() as u64))]);
        // Same outlined pill as the other buttons of the dark bar (the toolkit's own menu button
        // had a light fill under light text, in both themes).
        let button = ui.add_enabled(!ids.is_empty(), widgets::bar_button(t, &label));
        egui::Popup::menu(&button).show(|ui| {
            for folder in &self.folders {
                if ui.button(&folder.name).clicked() {
                    move_to(app, ids, Some(folder.id));
                }
            }
            if !self.folders.is_empty() {
                if ui.button(app.t("meetings-folder-none")).clicked() {
                    move_to(app, ids, None);
                }
                ui.separator();
            }
            if ui.button(app.t("meetings-folder-new-ellipsis")).clicked() {
                self.dialog = Some(Dialog::Create {
                    name: String::new(),
                    then_move: ids.to_vec(),
                });
            }
        });
    }

    /// The folder dialog, when one is open.
    pub fn dialogs(&mut self, ui: &Ui, app: &mut CraftApp, t: &Tokens) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        if let Dialog::Delete { id, name } = dialog {
            let (id, title) = (
                *id,
                app.t_args(
                    "meetings-folder-delete-title",
                    &[("name", name.clone().into())],
                ),
            );
            let text = widgets::ConfirmText {
                title: &title,
                body: &app.t("meetings-folder-delete-body"),
                confirm: &app.t("meetings-folder-delete"),
                cancel: &app.t("common-cancel"),
            };
            if let Some(confirmed) =
                widgets::confirm_modal(ui.ctx(), t, Id::unique("meetings-folder-delete"), &text)
            {
                self.dialog = None;
                if confirmed {
                    match app.shared.storage.delete_folder(id) {
                        Ok(()) => app.data_changed(),
                        Err(_) => app.notice = Some(app.t("common-error-generic")),
                    }
                }
            }
            return;
        }
        let creating = matches!(dialog, Dialog::Create { .. });
        let title = app.t(if creating {
            "meetings-folder-new-title"
        } else {
            "meetings-folder-rename-title"
        });
        let (hint, save, cancel) = (
            app.t("meetings-folder-name-hint"),
            app.t(if creating {
                "meetings-folder-create"
            } else {
                "common-save"
            }),
            app.t("common-cancel"),
        );
        let response = Modal::new(Id::unique("meetings-folder-name"))
            .frame(widgets::modal_frame(t))
            .show(ui.ctx(), |ui| {
                ui.set_width(theme::MODAL_WIDTH);
                widgets::dialog_title(ui, t, &title);
                ui.add_space(space::S);
                let name = match dialog {
                    Dialog::Create { name, .. } | Dialog::Rename { name, .. } => name,
                    Dialog::Delete { .. } => unreachable!("handled above"),
                };
                let edit = ui.add(
                    TextEdit::singleline(name)
                        .hint_text(&hint)
                        .char_limit(MAX_NAME_CHARS)
                        .desired_width(f32::INFINITY)
                        .min_size(egui::vec2(0.0, CONTROL_HEIGHT)),
                );
                if !edit.has_focus() && name.is_empty() {
                    edit.request_focus();
                }
                let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(space::L);
                let mut decision = None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ready = !name.trim().is_empty();
                    if ui
                        .add_enabled(ready, widgets::primary_button(t, &save))
                        .clicked()
                        || (entered && ready)
                    {
                        decision = Some(true);
                    }
                    if ui.add(widgets::secondary_button(t, &cancel)).clicked() {
                        decision = Some(false);
                    }
                });
                decision
            });
        let decision = match response.inner {
            Some(d) => Some(d),
            None if response.should_close() => Some(false),
            None => None,
        };
        let Some(confirmed) = decision else {
            return;
        };
        let dialog = self.dialog.take();
        if !confirmed {
            return;
        }
        let storage = &app.shared.storage;
        let done = match dialog {
            Some(Dialog::Create { name, then_move }) => {
                storage.create_folder(&name).and_then(|id| {
                    if then_move.is_empty() {
                        Ok(())
                    } else {
                        storage.move_to_folder(&then_move, Some(id))
                    }
                })
            }
            Some(Dialog::Rename { id, name }) => storage.rename_folder(id, &name),
            _ => Ok(()),
        };
        match done {
            Ok(()) => app.data_changed(),
            Err(_) => app.notice = Some(app.t("common-error-generic")),
        }
    }
}

fn move_to(app: &mut CraftApp, ids: &[MeetingId], folder: Option<FolderId>) {
    match app.shared.storage.move_to_folder(ids, folder) {
        Ok(()) => app.data_changed(),
        Err(_) => app.notice = Some(app.t("common-error-generic")),
    }
}
