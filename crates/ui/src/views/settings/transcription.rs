//! Transcription: choose the speech recognition model. Only open-source models are offered
//! (Parakeet for now); they all run on the Mac (Core ML, Neural Engine). A model downloads in
//! the background while the current one keeps working, then "Use" switches to it.

use cv_domain::TranscriptionModel;
use cv_domain::app::{Command, ModelState};
use egui::{RichText, Ui};

use crate::app::CraftApp;
use crate::icons::Icon;
use crate::theme::{self, Tokens, space};
use crate::views::{model_failure_text, model_status_text};
use crate::widgets::{self, TagKind};

/// Fixed facts shown for each model (i18n keys and size).
struct Card {
    name: &'static str,
    by: &'static str,
    about: &'static str,
    languages: &'static str,
    size_mb: u64,
    licence_url: &'static str,
}

fn card(model: TranscriptionModel) -> Card {
    match model {
        TranscriptionModel::ParakeetUltra => Card {
            name: "model-ultra-name",
            by: "model-ultra-by",
            about: "model-ultra-about",
            languages: "model-languages-25",
            size_mb: 632,
            licence_url: "https://huggingface.co/FluidInference/parakeet-ultra-coreml",
        },
        TranscriptionModel::ParakeetV3 => Card {
            name: "model-v3-name",
            by: "model-v3-by",
            about: "model-v3-about",
            languages: "model-languages-25",
            size_mb: 483,
            licence_url: "https://huggingface.co/FluidInference/parakeet-tdt-0.6b-v3-coreml",
        },
    }
}

pub fn show(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    ui.label(widgets::muted(t, app.t("settings-transcription-intro")));
    ui.add_space(space::M);
    let active = app.settings.transcription_model;
    let busy = app.state.meeting.is_some()
        || !matches!(app.state.dictation, cv_domain::app::DictationPhase::Idle)
        || app.state.file_job.as_ref().is_some_and(|j| !j.failed);
    for model in TranscriptionModel::ALL {
        model_card(ui, app, t, model, model == active, busy);
        ui.add_space(space::M);
    }
    ui.label(widgets::small_muted(
        t,
        app.t("settings-transcription-more"),
    ));
    ui.add_space(space::S);
    if ui
        .add(
            widgets::ghost_button(t, &app.t("settings-folder-models-open"))
                .small()
                .icon(Icon::Window),
        )
        .clicked()
    {
        cv_platform_macos::shell::open_folder(&app.shared.paths.models());
    }
    confirm_uninstall(ui, app, t);
    if app.state.catalog_download.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn model_card(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    model: TranscriptionModel,
    active: bool,
    busy: bool,
) {
    let c = card(model);
    let installed = app.state.installed_models.contains(&model);
    let fill = if active { t.lilac } else { t.surface };
    widgets::card_filled(ui, t, fill, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(app.t(c.name))
                    .size(theme::size::HEADING)
                    .family(theme::semibold())
                    .color(t.ink),
            );
            ui.add_space(space::S);
            if active {
                widgets::tag(ui, t, &app.t("model-tag-active"), TagKind::Mint);
            } else if installed {
                widgets::tag(ui, t, &app.t("model-tag-installed"), TagKind::Lilac);
            }
            if model == TranscriptionModel::ParakeetUltra {
                widgets::tag(ui, t, &app.t("model-tag-recommended"), TagKind::Sun);
            }
        });
        ui.label(widgets::small_muted(t, app.t(c.by)));
        ui.add_space(space::XS);
        ui.add(egui::Label::new(RichText::new(app.t(c.about)).color(t.ink)).wrap());
        ui.add_space(space::XS);
        ui.label(widgets::small_muted(
            t,
            app.t_args(
                "model-facts",
                &[
                    ("languages", app.t(c.languages).into()),
                    ("size", (c.size_mb as usize).into()),
                ],
            ),
        ));
        ui.hyperlink_to(
            RichText::new(app.t("model-licence")).size(theme::size::SMALL),
            c.licence_url,
        );
        ui.add_space(space::S);

        if active {
            ui.label(widgets::small_muted(
                t,
                model_status_text(app, &app.state.model),
            ));
            ui.add_space(space::XS);
            // The status line already shows the download of the model in use.
            if matches!(
                app.state.model,
                ModelState::Downloading { .. } | ModelState::Loading
            ) {
                return;
            }
        }
        let downloading = app
            .state
            .catalog_download
            .as_ref()
            .filter(|d| d.model == model)
            .cloned();
        if let Some(d) = downloading {
            if let Some(failure) = d.failure {
                ui.label(widgets::error_text(t, model_failure_text(app, &failure)));
                if ui
                    .add(widgets::secondary_button(t, &app.t("common-retry")).small())
                    .clicked()
                {
                    app.send(Command::DownloadModel(model));
                }
            } else {
                let fraction = if d.total == 0 {
                    0.0
                } else {
                    d.downloaded as f32 / d.total as f32
                };
                widgets::progress_bar(ui, t, fraction);
                ui.add_space(space::XS);
                ui.horizontal(|ui| {
                    ui.label(widgets::small_muted(
                        t,
                        app.t_args(
                            "model-downloading-mb",
                            &[
                                ("done", ((d.downloaded / 1_000_000) as usize).into()),
                                ("total", ((d.total / 1_000_000) as usize).into()),
                            ],
                        ),
                    ));
                    if ui
                        .add(widgets::ghost_button(t, &app.t("common-cancel")).small())
                        .clicked()
                    {
                        app.send(Command::CancelModelDownload);
                    }
                });
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if installed
                && !active
                && ui
                    .add_enabled(
                        !busy && !matches!(app.state.model, ModelState::Loading),
                        widgets::primary_button(t, &app.t("model-use")).icon(Icon::Check),
                    )
                    .clicked()
            {
                app.edit_settings(|s| s.transcription_model = model);
                app.send(Command::ReloadModel);
            }
            if installed {
                if ui
                    .add_enabled(
                        !busy,
                        widgets::secondary_button(t, &app.t("model-uninstall")).icon(Icon::Trash),
                    )
                    .clicked()
                {
                    app.settings_view_uninstall = Some(model);
                }
            } else if ui
                .add_enabled(
                    app.state.catalog_download.is_none()
                        && !matches!(app.state.model, ModelState::Downloading { .. }),
                    widgets::primary_button(t, &app.t("model-install")).icon(Icon::Download),
                )
                .clicked()
            {
                if active {
                    app.send(Command::StartModelDownload);
                } else {
                    app.send(Command::DownloadModel(model));
                }
            }
        });
        if busy && installed {
            ui.label(widgets::small_muted(t, app.t("model-use-later")));
        }
    });
}

/// Asks before uninstalling; switches to another installed model first when the one in use is
/// uninstalled.
fn confirm_uninstall(ui: &Ui, app: &mut CraftApp, t: &Tokens) {
    let Some(model) = app.settings_view_uninstall else {
        return;
    };
    let active = app.settings.transcription_model;
    let other = app
        .state
        .installed_models
        .iter()
        .copied()
        .find(|m| *m != model);
    let body = if model != active {
        app.t("model-uninstall-body")
    } else if other.is_some() {
        app.t("model-uninstall-switch-body")
    } else {
        app.t("model-uninstall-last-body")
    };
    let text = widgets::ConfirmText {
        title: &app.t_args(
            "model-uninstall-title",
            &[("name", app.t(card(model).name).into())],
        ),
        body: &body,
        confirm: &app.t("model-uninstall"),
        cancel: &app.t("common-cancel"),
    };
    if let Some(confirmed) =
        widgets::confirm_modal(ui.ctx(), t, egui::Id::unique("model-uninstall"), &text)
    {
        app.settings_view_uninstall = None;
        if confirmed {
            if model == active
                && let Some(other) = other
            {
                app.edit_settings(|s| s.transcription_model = other);
                app.send(Command::ReloadModel);
            }
            app.send(Command::DeleteModel(model));
        }
    }
}
