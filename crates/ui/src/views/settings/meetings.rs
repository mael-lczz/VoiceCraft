//! Meetings: system audio, summary language, AI provider.

use cv_domain::AutoSummary;
use cv_domain::app::{AiModels, Command};
use cv_domain::settings::{ProviderKind, SummaryLanguage};
use egui::{Key, TextEdit, Ui};

use super::choices::{SUMMARY_LANGUAGES, summary_language_from_code, summary_language_key};
use super::{SettingsView, text_field, toggle};
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::views::ai_failure_text;
use crate::widgets::{self, ButtonKind, PillButton, TagKind};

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
    let label = app.t("settings-detect-calls");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.detect_calls,
        |s, v| {
            s.meetings.detect_calls = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-detect-calls-hint"));
    let label = app.t("settings-open-panel");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.open_panel,
        |s, v| {
            s.meetings.open_panel = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-open-panel-hint"));
    let label = app.t("settings-identify-speakers");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.identify_speakers,
        |s, v| {
            s.meetings.identify_speakers = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-identify-speakers-hint"));
    if app.settings.meetings.identify_speakers {
        my_voice(ui, app, t);
    }
    let label = app.t("settings-auto-summary");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.auto_summary,
        |s, v| {
            s.meetings.auto_summary = v;
            // Switching it off takes the agreement back: switching it on asks again.
            s.meetings.auto_summary_consent = None;
        },
    );
    super::switch_hint(ui, &app.t("settings-auto-summary-hint"));
    if let Some(service) = app.settings.ai.online_service()
        && app.settings.auto_summary() == AutoSummary::Allowed
    {
        super::switch_hint(
            ui,
            &app.t_args("auto-summary-allowed", &[("service", service.into())]),
        );
    }
    crate::views::auto_summary_question(ui, app, t, None);
    summary_language(ui, app, t);

    widgets::section_header(ui, t, &app.t("settings-provider"));
    provider_choice(ui, app, view, t);
    let provider = app.settings.ai.provider;
    request_models(app, view, provider);
    match provider {
        ProviderKind::Ollama => ollama_fields(ui, app, view, t),
        ProviderKind::OpenAiCompatible => {
            openai_fields(ui, app, view, t);
            api_key(ui, app, view, t, provider);
        }
        ProviderKind::Anthropic | ProviderKind::OpenAi | ProviderKind::Mistral => {
            api_key(ui, app, view, t, provider);
            cloud_model(ui, app, view, t, provider);
        }
    }
    ui.add_space(space::S);
    test_row(ui, app, t);
    ui.add_space(space::S);
    ui.label(widgets::muted(t, app.t("settings-provider-note")));
}

/// "Recognise my voice": the switch, what is known, and a button to forget it.
fn my_voice(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let label = app.t("settings-my-voice");
    toggle(
        ui,
        app,
        &label,
        |s| s.meetings.learn_my_voice,
        |s, v| {
            s.meetings.learn_my_voice = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-my-voice-hint"));
    let progress = app.state.my_voice;
    ui.horizontal(|ui| {
        let (key, kind) = if progress >= 1.0 {
            ("settings-my-voice-known", TagKind::Mint)
        } else {
            ("settings-my-voice-learning", TagKind::Sun)
        };
        widgets::tag(ui, t, &app.t(key), kind);
        if progress > 0.0
            && ui
                .add(widgets::secondary_button(t, &app.t("settings-my-voice-forget")).small())
                .clicked()
        {
            app.send(Command::ForgetMyVoice);
        }
    });
    ui.add_space(space::S);
}

fn summary_language(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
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
    let chosen = widgets::form_row(ui, t, &label, None, |ui, _| {
        widgets::dropdown(ui, "settings-summary-language", &label, &current, &options)
    });
    if let Some(language) = chosen {
        app.edit_settings(|s| s.meetings.summary_language = language);
    }
}

/// Display name key of a provider.
pub(super) fn provider_name_key(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Anthropic => "settings-provider-anthropic",
        ProviderKind::OpenAi => "settings-provider-chatgpt",
        ProviderKind::Mistral => "settings-provider-mistral",
        ProviderKind::Ollama => "settings-provider-ollama",
        ProviderKind::OpenAiCompatible => "settings-provider-openai",
    }
}

fn provider_description_key(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Anthropic => "settings-provider-anthropic-desc",
        ProviderKind::OpenAi => "settings-provider-chatgpt-desc",
        ProviderKind::Mistral => "settings-provider-mistral-desc",
        ProviderKind::Ollama => "settings-provider-ollama-desc",
        ProviderKind::OpenAiCompatible => "settings-provider-openai-desc",
    }
}

/// Where to get an API key (plain text).
fn key_site(kind: ProviderKind) -> Option<&'static str> {
    match kind {
        ProviderKind::Anthropic => Some("console.anthropic.com"),
        ProviderKind::OpenAi => Some("platform.openai.com"),
        ProviderKind::Mistral => Some("console.mistral.ai"),
        ProviderKind::Ollama | ProviderKind::OpenAiCompatible => None,
    }
}

/// The model setting of a provider that offers a list of models.
fn model_mut(settings: &mut cv_domain::Settings, kind: ProviderKind) -> &mut String {
    match kind {
        ProviderKind::Anthropic => &mut settings.ai.anthropic.model,
        ProviderKind::OpenAi => &mut settings.ai.openai_cloud.model,
        ProviderKind::Mistral => &mut settings.ai.mistral.model,
        ProviderKind::Ollama => &mut settings.ai.ollama.model,
        ProviderKind::OpenAiCompatible => &mut settings.ai.openai.model,
    }
}

fn model_of(settings: &cv_domain::Settings, kind: ProviderKind) -> String {
    match kind {
        ProviderKind::Anthropic => settings.ai.anthropic.model.clone(),
        ProviderKind::OpenAi => settings.ai.openai_cloud.model.clone(),
        ProviderKind::Mistral => settings.ai.mistral.model.clone(),
        ProviderKind::Ollama => settings.ai.ollama.model.clone(),
        ProviderKind::OpenAiCompatible => settings.ai.openai.model.clone(),
    }
}

/// Buffer name of the hand-typed model field.
fn model_buffer(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Anthropic => "model_anthropic",
        ProviderKind::OpenAi => "model_openai_cloud",
        ProviderKind::Mistral => "model_mistral",
        ProviderKind::Ollama => "ollama_model",
        ProviderKind::OpenAiCompatible => "openai_model",
    }
}

/// Asks for the model list once per provider and key state (selection, key saved).
fn request_models(app: &CraftApp, view: &mut SettingsView, kind: ProviderKind) {
    if kind == ProviderKind::OpenAiCompatible {
        return;
    }
    if app.state.api_keys.get(kind) {
        if view.models_requested != Some((kind, true)) {
            app.send(Command::ListAiModels(kind));
            view.models_requested = Some((kind, true));
        }
    } else {
        view.models_requested = None;
    }
}

/// Row of selectable provider pills with a one-line description below.
fn provider_choice(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let current = app.settings.ai.provider;
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        for kind in [
            ProviderKind::Anthropic,
            ProviderKind::OpenAi,
            ProviderKind::Mistral,
            ProviderKind::Ollama,
            ProviderKind::OpenAiCompatible,
        ] {
            let selected = current == kind;
            let label = app.t(provider_name_key(kind));
            let button = PillButton::new(t, ButtonKind::Tab { selected }, &label);
            if ui.add(button).clicked() && !selected {
                chosen = Some(kind);
            }
        }
    });
    if let Some(kind) = chosen {
        view.api_key.clear();
        app.edit_settings(|s| s.ai.provider = kind);
    }
    ui.add(
        egui::Label::new(widgets::muted(
            t,
            app.t(provider_description_key(app.settings.ai.provider)),
        ))
        .wrap(),
    );
    ui.add_space(space::S);
}

/// Choice in a model dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ModelChoice {
    Model(String),
    Other,
}

/// Models offered for `kind`, if the last request succeeded.
fn loaded_models(app: &CraftApp, kind: ProviderKind) -> Option<&[String]> {
    match &app.state.ai_models {
        AiModels::Loaded(k, list) if *k == kind => Some(list),
        _ => None,
    }
}

/// Dropdown of the loaded models (the current one always included), "Other model…", a refresh
/// button and the loading / error state. Typing a name by hand shows a text field.
fn model_row(
    ui: &mut Ui,
    app: &mut CraftApp,
    view: &mut SettingsView,
    t: &Tokens,
    kind: ProviderKind,
) {
    let current = model_of(&app.settings, kind);
    let manual = view.manual_model.contains(&kind);
    let label = app.t("settings-model");
    let other = app.t("settings-model-other");
    let mut options: Vec<(ModelChoice, String)> = Vec::new();
    let list = loaded_models(app, kind);
    if !current.is_empty() && list.is_none_or(|l| !l.contains(&current)) {
        options.push((ModelChoice::Model(current.clone()), current.clone()));
    }
    for name in list.unwrap_or_default() {
        options.push((ModelChoice::Model(name.clone()), name.clone()));
    }
    options.push((ModelChoice::Other, other));
    let selected = if manual {
        ModelChoice::Other
    } else {
        ModelChoice::Model(current.clone())
    };
    let hint = app.t("settings-model-hint");
    let loading = matches!(&app.state.ai_models, AiModels::Loading(k) if *k == kind);
    let failure = match &app.state.ai_models {
        AiModels::Failed(k, failure) if *k == kind => Some(*failure),
        _ => None,
    };
    let can_list = app.state.api_keys.get(kind);
    let (picked, typed, refresh) = widgets::form_row(ui, t, &label, None, |ui, id| {
        let picked = widgets::dropdown(ui, ("model", kind as u8), &label, &selected, &options);
        let mut typed = None;
        if manual {
            let (response, done) =
                text_field(ui, &mut view.buffers, model_buffer(kind), &current, &hint);
            response.labelled_by(id);
            typed = done;
        }
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            refresh = ui
                .add_enabled(
                    can_list && !loading,
                    widgets::ghost_button(t, &app.t("settings-models-refresh"))
                        .icon(crate::icons::Icon::Refresh)
                        .small(),
                )
                .clicked();
            if loading {
                ui.label(widgets::small_muted(t, app.t("settings-models-loading")));
            }
        });
        if let Some(failure) = failure {
            error_with_detail(ui, app, t, failure);
        }
        (picked, typed, refresh)
    });
    match picked {
        Some(ModelChoice::Other) => {
            if !view.manual_model.contains(&kind) {
                view.manual_model.push(kind);
            }
            view.buffers.remove(model_buffer(kind));
        }
        Some(ModelChoice::Model(name)) => {
            view.manual_model.retain(|k| *k != kind);
            view.buffers.remove(model_buffer(kind));
            app.edit_settings(|s| *model_mut(s, kind) = name);
        }
        None => {}
    }
    if let Some(name) = typed {
        app.edit_settings(|s| *model_mut(s, kind) = name.trim().to_owned());
    }
    if refresh {
        app.send(Command::ListAiModels(kind));
    }
}

/// The mapped message of a failure plus the provider's own words in small muted text.
fn error_with_detail(ui: &mut Ui, app: &CraftApp, t: &Tokens, kind: cv_domain::app::FailureKind) {
    ui.add(egui::Label::new(widgets::error_text(t, ai_failure_text(app, kind))).wrap());
    if let Some(detail) = &app.state.ai_error_detail {
        ui.add(egui::Label::new(widgets::small_muted(t, detail.clone())).wrap());
    }
}

fn cloud_model(
    ui: &mut Ui,
    app: &mut CraftApp,
    view: &mut SettingsView,
    t: &Tokens,
    kind: ProviderKind,
) {
    model_row(ui, app, view, t, kind);
}

fn ollama_fields(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let url = app.settings.ai.ollama.base_url.clone();
    let url_label = app.t("settings-base-url");
    let new_url = widgets::form_row(ui, t, &url_label, None, |ui, id| {
        let (response, done) = text_field(ui, &mut view.buffers, "ollama_url", &url, "");
        response.labelled_by(id);
        done
    });
    if let Some(u) = new_url {
        view.models_requested = None;
        app.edit_settings(|s| s.ai.ollama.base_url = u.trim().to_owned());
        app.send(Command::ListAiModels(ProviderKind::Ollama));
    }
    model_row(ui, app, view, t, ProviderKind::Ollama);
}

fn openai_fields(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let (url, model) = (
        app.settings.ai.openai.base_url.clone(),
        app.settings.ai.openai.model.clone(),
    );
    let (url_label, model_label) = (app.t("settings-base-url"), app.t("settings-model"));
    let hint = app.t("settings-model-hint");
    let new_url = widgets::form_row(ui, t, &url_label, None, |ui, id| {
        let (response, done) = text_field(ui, &mut view.buffers, "openai_url", &url, "");
        response.labelled_by(id);
        done
    });
    let new_model = widgets::form_row(ui, t, &model_label, None, |ui, id| {
        let (response, done) = text_field(ui, &mut view.buffers, "openai_model", &model, &hint);
        response.labelled_by(id);
        done
    });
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

/// The key goes to the Keychain through a command and is never stored in the settings nor shown.
fn api_key(
    ui: &mut Ui,
    app: &mut CraftApp,
    view: &mut SettingsView,
    t: &Tokens,
    kind: ProviderKind,
) {
    let label = app.t("settings-api-key");
    let present = app.state.api_keys.get(kind);
    let hint =
        key_site(kind).map(|site| app.t_args("settings-api-key-where", &[("site", site.into())]));
    let (save, remove) = widgets::form_row(ui, t, &label, hint.as_deref(), |ui, id| {
        let field = ui.add(TextEdit::singleline(&mut view.api_key).password(true));
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        field.labelled_by(id);
        let mut save = entered;
        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            let can_save = !view.api_key.trim().is_empty();
            save |= ui
                .add_enabled(
                    can_save,
                    widgets::secondary_button(t, &app.t("settings-api-key-save")).small(),
                )
                .clicked();
            if present {
                widgets::tag(ui, t, &app.t("settings-api-key-present"), TagKind::Mint);
                remove = ui
                    .add(widgets::ghost_button(t, &app.t("settings-api-key-remove")).small())
                    .clicked();
            }
        });
        (save, remove)
    });
    let typed = view.api_key.trim().to_owned();
    if save && !typed.is_empty() {
        app.send(Command::SetApiKey {
            provider: kind,
            key: Some(typed),
        });
        view.api_key.clear();
        if kind != ProviderKind::OpenAiCompatible {
            app.send(Command::ListAiModels(kind));
            view.models_requested = Some((kind, true));
        }
    }
    if remove {
        app.send(Command::SetApiKey {
            provider: kind,
            key: None,
        });
        view.api_key.clear();
        view.models_requested = None;
    }
}

fn test_row(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let running = matches!(app.state.ai_test, Some(None));
    ui.horizontal_wrapped(|ui| {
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
        if let Some(Some(Ok(()))) = &app.state.ai_test {
            ui.label(app.t("settings-test-ok"));
        }
    });
    if let Some(Some(Err(kind))) = &app.state.ai_test {
        error_with_detail(ui, app, t, *kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [ProviderKind; 5] = [
        ProviderKind::Anthropic,
        ProviderKind::OpenAi,
        ProviderKind::Mistral,
        ProviderKind::Ollama,
        ProviderKind::OpenAiCompatible,
    ];

    #[test]
    fn each_provider_edits_its_own_model() {
        let mut settings = cv_domain::Settings::default();
        for (i, kind) in ALL.into_iter().enumerate() {
            *model_mut(&mut settings, kind) = format!("model-{i}");
        }
        for (i, kind) in ALL.into_iter().enumerate() {
            assert_eq!(model_of(&settings, kind), format!("model-{i}"));
        }
    }

    #[test]
    fn only_hosted_providers_link_to_a_key_page() {
        assert_eq!(
            key_site(ProviderKind::Anthropic),
            Some("console.anthropic.com")
        );
        assert_eq!(key_site(ProviderKind::Mistral), Some("console.mistral.ai"));
        assert_eq!(key_site(ProviderKind::Ollama), None);
        assert_eq!(key_site(ProviderKind::OpenAiCompatible), None);
    }

    #[test]
    fn buffers_are_distinct_per_provider() {
        let mut names: Vec<_> = ALL.into_iter().map(model_buffer).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ALL.len());
    }
}
