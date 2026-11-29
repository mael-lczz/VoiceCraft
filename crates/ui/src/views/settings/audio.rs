//! Settings › My data › Meeting audio: keep the recordings of meetings, for how long, and
//! manage the files (listen, show in Finder, delete one or all).

use cv_domain::MeetingId;
use cv_domain::settings::AUDIO_RETENTION_CHOICES;
use egui::{Id, RichText, Ui};

use super::{SettingsView, switch_hint, toggle};
use crate::app::CraftApp;
use crate::format::{format_local, num};
use crate::theme::{self, Tokens, space};
use crate::views::meetings::audio::{AudioRow, format_size};
use crate::widgets::{self, ConfirmText};

/// Which confirmation is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    One(MeetingId),
    All,
}

/// Shows the section (header included).
pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    view.audio.refresh(app, true);
    widgets::section_header(ui, t, &app.t("settings-audio"));
    let label = app.t("settings-audio-keep");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.keep_audio,
        |s, v| s.meetings.keep_audio = v,
    );
    switch_hint(ui, &app.t("settings-audio-keep-hint"));

    let options: Vec<(Option<u32>, String)> = AUDIO_RETENTION_CHOICES
        .iter()
        .map(|days| {
            let text = match days {
                None => app.t("settings-audio-retention-forever"),
                Some(d) => app.t_args(
                    "settings-audio-retention-days",
                    &[("count", num(u64::from(*d)))],
                ),
            };
            (*days, text)
        })
        .collect();
    let label = app.t("settings-audio-retention");
    let current = app.settings.meetings.audio_retention_days;
    let chosen = widgets::form_row(
        ui,
        t,
        &label,
        Some(&app.t("settings-audio-retention-hint")),
        |ui, _| widgets::dropdown(ui, "settings-audio-retention", &label, &current, &options),
    );
    if let Some(days) = chosen {
        app.edit_settings(|s| s.meetings.audio_retention_days = days);
    }
    ui.add_space(space::S);

    let count = view.audio.count();
    let total = view.audio.total_bytes();
    let rows: Vec<AudioRow> = view.audio.rows().to_vec();
    let mut action: Option<Confirm> = None;
    widgets::card(ui, t, |ui| {
        let summary = if count == 0 {
            app.t("settings-audio-empty")
        } else {
            app.t_args(
                "settings-audio-summary",
                &[
                    ("count", num(count as u64)),
                    ("size", format_size(app, total).into()),
                ],
            )
        };
        ui.label(
            RichText::new(summary)
                .family(theme::semibold())
                .color(t.ink),
        );
        for row in &rows {
            ui.add_space(space::S);
            if let Some(a) = audio_row(ui, app, t, row) {
                action = Some(a);
            }
        }
        if count > rows.len() {
            ui.add_space(space::S);
            let more = count - rows.len();
            ui.label(widgets::small_muted(
                t,
                app.t_args("settings-audio-more", &[("count", num(more as u64))]),
            ));
        }
        ui.add_space(space::M);
        ui.horizontal_wrapped(|ui| {
            let open = widgets::secondary_button(t, &app.t("settings-audio-open-folder"))
                .icon(crate::icons::Icon::Window);
            if ui.add(open).clicked() {
                cv_platform_macos::shell::open_folder(
                    &app.shared.paths.root().join("meeting-audio"),
                );
            }
            let delete = widgets::danger_button(t, &app.t("settings-audio-delete-all"))
                .icon(crate::icons::Icon::Trash);
            if ui.add_enabled(count > 0, delete).clicked() {
                action = Some(Confirm::All);
            }
        });
    });
    if let Some(a) = action {
        view.confirm_audio = Some(a);
    }
    confirm(ui, app, view, t, (count, total));
    ui.add_space(space::S);
}

/// One recording: title, date and size, and its three buttons. Returns a requested deletion.
fn audio_row(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, row: &AudioRow) -> Option<Confirm> {
    let mut action = None;
    ui.push_id(row.id.0, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_height(theme::CONTROL_HEIGHT);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        widgets::secondary_button(t, &app.t("settings-audio-row-delete"))
                            .small()
                            .icon(crate::icons::Icon::Trash),
                    )
                    .clicked()
                {
                    action = Some(Confirm::One(row.id));
                }
                if ui
                    .add(
                        widgets::secondary_button(t, &app.t("meetings-audio-reveal"))
                            .small()
                            .icon(crate::icons::Icon::Window),
                    )
                    .clicked()
                {
                    cv_platform_macos::shell::reveal_in_finder(&row.path);
                }
                if ui
                    .add(
                        widgets::secondary_button(t, &app.t("meetings-audio-listen"))
                            .small()
                            .icon(crate::icons::Icon::Play),
                    )
                    .clicked()
                {
                    crate::player::listen(app, &row.path);
                }
                let width = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(width, theme::CONTROL_HEIGHT),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(&row.title)
                                    .family(theme::semibold())
                                    .color(t.ink),
                            )
                            .truncate(),
                        );
                        let when = format_local(row.started_ms, &app.t("datetime-format"));
                        ui.add(
                            egui::Label::new(widgets::small_muted(
                                t,
                                format!("{when} · {}", format_size(app, row.size)),
                            ))
                            .truncate(),
                        );
                    },
                );
            });
        });
        if crate::player::is_open(app, &row.path) {
            ui.add_space(space::XS);
            crate::player::bar(ui, app, t, &row.path);
        }
    });
    action
}

/// Confirmation modals for deleting one recording or all of them.
fn confirm(
    ui: &Ui,
    app: &mut CraftApp,
    view: &mut SettingsView,
    t: &Tokens,
    (count, total): (usize, u64),
) {
    let Some(which) = view.confirm_audio else {
        return;
    };
    let (title, body) = match which {
        Confirm::One(_) => (
            app.t("meetings-audio-delete-title"),
            app.t("meetings-audio-delete-body"),
        ),
        Confirm::All => (
            app.t_args(
                "settings-audio-confirm-all-title",
                &[("count", num(count as u64))],
            ),
            app.t_args(
                "settings-audio-confirm-all-body",
                &[
                    ("count", num(count as u64)),
                    ("size", format_size(app, total).into()),
                ],
            ),
        ),
    };
    let text = ConfirmText {
        title: &title,
        body: &body,
        confirm: &app.t("common-delete"),
        cancel: &app.t("common-cancel"),
    };
    let Some(confirmed) =
        widgets::confirm_modal(ui.ctx(), t, Id::unique("settings-audio-confirm"), &text)
    else {
        return;
    };
    view.confirm_audio = None;
    if !confirmed {
        return;
    }
    // Stop the sound first: the file being listened to may be the one going away.
    crate::player::stop_all(app);
    match which {
        Confirm::One(id) => {
            cv_storage::audio::delete_audio(&app.shared.paths, id);
        }
        Confirm::All => {
            cv_storage::audio::delete_all_audio(&app.shared.paths);
        }
    }
    view.audio.invalidate();
}
