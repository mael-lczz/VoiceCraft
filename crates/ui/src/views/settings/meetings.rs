//! Meetings: system audio, summary language, AI provider.

use cv_domain::app::Command;
use cv_domain::settings::{ProviderKind, SummaryLanguage};
use egui::{Grid, TextEdit, Ui};

use super::choices::{SUMMARY_LANGUAGES, summary_language_from_code, summary_language_key};
use super::{KeyNotice, SettingsView, text_field, toggle};
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::views::ai_failure_text;
use crate::widgets;

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let label = app.t("settings-system-audio");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.capture_system_audio,
        |s, v| {
            s.meetings.capture_system_audio = v;
        },
    );
    ui.add_space(space::S);
    summary_language(ui, app);

    widgets::section_header(ui, t, &app.t("settings-provider"));
    provider_choice(ui, app);
    ui.add_space(space::S);
    match app.settings.ai.provider {
        ProviderKind::Ollama => ollama_fields(ui, app, view),
        ProviderKind::OpenAiCompatible => {
            openai_fields(ui, app, view);
            api_key(ui, app, view, t);
        }
    }
    ui.add_space(space::S);
    test_row(ui, app, t);
    ui.add_space(space::S);
    ui.label(widgets::muted(t, app.t("settings-provider-note")));
}

fn summary_language(ui: &mut Ui, app: &mut CraftApp) {
    let current = app.settings.meetings.summary_language.clone();
    let mut options: Vec<(SummaryLanguage, String)> = vec![(
        SummaryLanguage::SameAsMeeting,
        app.t("settings-summary-language-same"),
    )];
    for (code, key) in SUMMARY_LANGUAGES {
        if let Some(language) = summary_language_from_code(code) {
            options.push((language, app.t(key)));
        }
    }
    if summary_language_key(&current).is_none()
        && let SummaryLanguage::Code(code) = &current
    {
        options.push((current.clone(), code.clone()));
    }
    let label = app.t("settings-summary-language");
    let chosen = Grid::new("settings-summary-language-grid")
        .num_columns(2)
        .spacing([space::L, space::S])
        .show(ui, |ui| {
            widgets::form_row(ui, &label, |ui, _| {
                widgets::dropdown(ui, "settings-summary-language", &label, &current, &options)
            })
        })
        .inner;
    if let Some(language) = chosen {
        app.edit_settings(|s| s.meetings.summary_language = language);
    }
}

fn provider_choice(ui: &mut Ui, app: &mut CraftApp) {
    let current = app.settings.ai.provider;
    for (kind, key) in [
        (ProviderKind::Ollama, "settings-provider-ollama"),
        (ProviderKind::OpenAiCompatible, "settings-provider-openai"),
    ] {
        if ui.radio(current == kind, app.t(key)).clicked() && current != kind {
            app.edit_settings(|s| s.ai.provider = kind);
        }
    }
}

fn ollama_fields(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView) {
    let (url, model) = (
        app.settings.ai.ollama.base_url.clone(),
        app.settings.ai.ollama.model.clone(),
    );
    let (url_label, model_label) = (app.t("settings-base-url"), app.t("settings-model"));
    let hint = app.t("settings-model-hint");
    let (new_url, new_model) = Grid::new("settings-ollama-grid")
        .num_columns(2)
        .spacing([space::L, space::S])
        .show(ui, |ui| {
            let u = widgets::form_row(ui, &url_label, |ui, id| {
                let (response, done) = text_field(ui, &mut view.buffers, "ollama_url", &url, "");
                response.labelled_by(id);
                done
            });
            let m = widgets::form_row(ui, &model_label, |ui, id| {
                let (response, done) =
                    text_field(ui, &mut view.buffers, "ollama_model", &model, &hint);
                response.labelled_by(id);
                done
            });
            (u, m)
        })
        .inner;
    if new_url.is_some() || new_model.is_some() {
        app.edit_settings(|s| {
            if let Some(u) = new_url {
                s.ai.ollama.base_url = u.trim().to_owned();
            }
            if let Some(m) = new_model {
                s.ai.ollama.model = m.trim().to_owned();
            }
        });
    }
}

fn openai_fields(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView) {
    let (url, model) = (
        app.settings.ai.openai.base_url.clone(),
        app.settings.ai.openai.model.clone(),
    );
    let (url_label, model_label) = (app.t("settings-base-url"), app.t("settings-model"));
    let hint = app.t("settings-model-hint");
    let (new_url, new_model) = Grid::new("settings-openai-grid")
        .num_columns(2)
        .spacing([space::L, space::S])
        .show(ui, |ui| {
            let u = widgets::form_row(ui, &url_label, |ui, id| {
                let (response, done) = text_field(ui, &mut view.buffers, "openai_url", &url, "");
                response.labelled_by(id);
                done
            });
            let m = widgets::form_row(ui, &model_label, |ui, id| {
                let (response, done) =
                    text_field(ui, &mut view.buffers, "openai_model", &model, &hint);
                response.labelled_by(id);
                done
            });
            (u, m)
        })
        .inner;
    if new_url.is_some() || new_model.is_some() {
        app.edit_settings(|s| {
            if let Some(u) = new_url {
                s.ai.openai.base_url = u.trim().to_owned();
            }
            if let Some(m) = new_model {
                s.ai.openai.model = m.trim().to_owned();
            }
        });
    }
}

/// The key goes to the Keychain through a command and is never stored in the settings.
fn api_key(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let label = app.t("settings-api-key");
    ui.add_space(space::S);
    ui.horizontal(|ui| {
        let name = ui.label(&label);
        ui.add(
            TextEdit::singleline(&mut view.api_key)
                .password(true)
                .desired_width(240.0),
        )
        .labelled_by(name.id);
        let can_save = !view.api_key.trim().is_empty();
        if ui
            .add_enabled(
                can_save,
                widgets::secondary_button(t, &app.t("settings-api-key-save")),
            )
            .clicked()
        {
            app.send(Command::SetApiKey(Some(view.api_key.trim().to_owned())));
            view.api_key.clear();
            view.key_notice = Some(KeyNotice::Saved);
        }
        if ui
            .add(widgets::secondary_button(
                t,
                &app.t("settings-api-key-remove"),
            ))
            .clicked()
        {
            app.send(Command::SetApiKey(None));
            view.api_key.clear();
            view.key_notice = Some(KeyNotice::Removed);
        }
    });
    match view.key_notice {
        Some(KeyNotice::Saved) => {
            ui.label(widgets::small_muted(t, app.t("settings-api-key-saved")));
        }
        Some(KeyNotice::Removed) => {
            ui.label(widgets::small_muted(t, app.t("settings-api-key-removed")));
        }
        None => {}
    }
}

fn test_row(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let running = matches!(app.state.ai_test, Some(None));
    ui.horizontal(|ui| {
        let label = if running {
            app.t("settings-test-running")
        } else {
            app.t("settings-test")
        };
        if ui
            .add_enabled(!running, widgets::secondary_button(t, &label))
            .clicked()
        {
            app.send(Command::TestAiProvider);
        }
        match &app.state.ai_test {
            Some(Some(Ok(()))) => {
                ui.label(app.t("settings-test-ok"));
            }
            Some(Some(Err(kind))) => {
                ui.label(widgets::error_text(t, ai_failure_text(app, *kind)));
            }
            Some(None) | None => {}
        }
    });
}
