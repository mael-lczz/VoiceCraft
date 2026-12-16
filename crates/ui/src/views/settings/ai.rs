//! Settings › AI and MCP: the AI provider and its main model, the model of each job, the
//! dictation clean-up, automatic summaries, then the MCP access of AI apps.

use cv_domain::AutoSummary;
use cv_domain::app::{AiModels, Command};
use cv_domain::settings::{AiJob, AppCategory, ProviderKind, SummaryLanguage, WritingStyle};
use egui::{Key, TextEdit, Ui};

use super::choices::{SUMMARY_LANGUAGES, summary_language_from_code, summary_language_key};
use super::{SettingsView, switch_hint, text_field, toggle};
use crate::app::CraftApp;
use crate::theme::{Tokens, space};
use crate::views::ai_failure_text;
use crate::widgets::{self, ButtonKind, PillButton, TagKind};

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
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

    widgets::section_header(ui, t, &app.t("settings-task-models"));
    task_models(ui, app, view, t, provider);

    widgets::section_header(ui, t, &app.t("settings-ai-dictation"));
    dictation_cleanup(ui, app, t);

    widgets::section_header(ui, t, &app.t("settings-ai-summaries"));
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
    switch_hint(ui, &app.t("settings-auto-summary-hint"));
    if let Some(service) = app.settings.ai.online_service()
        && app.settings.auto_summary() == AutoSummary::Allowed
    {
        switch_hint(
            ui,
            &app.t_args("auto-summary-allowed", &[("service", service.into())]),
        );
    }
    crate::views::auto_summary_question(ui, app, t, None);
    summary_language(ui, app, t);
    ui.add_space(space::S);
    let label = app.t("settings-share-vocabulary");
    toggle(
        ui,
        app,
        &label,
        |s| s.ai.share_vocabulary,
        |s, v| s.ai.share_vocabulary = v,
    );
    switch_hint(ui, &app.t("settings-share-vocabulary-hint"));

    widgets::section_header(ui, t, &app.t("settings-ai-mcp"));
    super::mcp::show(ui, app, t);
}

/// One model row per job; each starts on the main model.
fn task_models(
    ui: &mut Ui,
    app: &mut CraftApp,
    view: &mut SettingsView,
    t: &Tokens,
    provider: ProviderKind,
) {
    ui.add(egui::Label::new(widgets::muted(t, app.t("settings-task-models-hint"))).wrap());
    ui.add_space(space::S);
    for job in AiJob::ALL {
        let key = match job {
            AiJob::Dictation => "settings-task-model-dictation",
            AiJob::Summary => "settings-task-model-summary",
            AiJob::Chat => "settings-task-model-chat",
        };
        let label = app.t(key);
        model_row(ui, app, view, t, provider, Slot::Job(job), &label);
    }
}

/// "Tidy up with AI" after each dictation: the switch, how it works, the style of each kind of
/// app.
fn dictation_cleanup(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let label = app.t("settings-ai-cleanup");
    toggle(
        ui,
        app,
        &label,
        |s| s.dictation.ai_cleanup,
        |s, v| {
            s.dictation.ai_cleanup = v;
        },
    );
    switch_hint(ui, &app.t("settings-ai-cleanup-hint"));
    if app.settings.dictation.ai_cleanup {
        ui.add_space(space::S);
        let provider = app.t(provider_name_key(app.settings.ai.provider));
        widgets::card_filled(ui, t, t.lilac, |ui| {
            ui.label(
                egui::RichText::new(app.t("settings-ai-cleanup-how-title"))
                    .family(crate::theme::semibold())
                    .color(t.ink),
            );
            ui.add_space(space::XS);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        app.t_args("settings-ai-cleanup-how", &[("provider", provider.into())]),
                    )
                    .color(t.ink),
                )
                .wrap(),
            );
        });
        ui.add_space(space::S);
        let styles = [
            (WritingStyle::Natural, app.t("settings-style-natural")),
            (WritingStyle::Formal, app.t("settings-style-formal")),
            (WritingStyle::Casual, app.t("settings-style-casual")),
        ];
        for category in AppCategory::ALL {
            let (name_key, apps_key) = match category {
                AppCategory::Email => ("settings-apps-email", "settings-apps-email-list"),
                AppCategory::Chat => ("settings-apps-chat", "settings-apps-chat-list"),
                AppCategory::Notes => ("settings-apps-notes", "settings-apps-notes-list"),
                AppCategory::Code => ("settings-apps-code", "settings-apps-code-list"),
                AppCategory::Other => ("settings-apps-other", "settings-apps-other-list"),
            };
            let (name, apps) = (app.t(name_key), app.t(apps_key));
            let current = app.settings.dictation.app_styles.get(category);
            let chosen = widgets::form_row(ui, t, &name, Some(&apps), |ui, _| {
                widgets::dropdown(ui, ("app-style", category as u8), &name, &current, &styles)
            });
            if let Some(style) = chosen {
                app.edit_settings(|s| s.dictation.app_styles.set(category, style));
            }
        }
    }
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
fn provider_name_key(kind: ProviderKind) -> &'static str {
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

/// Which model setting a model row edits: the provider's main model, or the one of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slot {
    Main,
    Job(AiJob),
}

fn set_model(settings: &mut cv_domain::Settings, kind: ProviderKind, slot: Slot, name: String) {
    match slot {
        Slot::Main => *settings.ai.model_mut(kind) = name,
        Slot::Job(job) => *settings.ai.task_models_mut(kind).get_mut(job) = name,
    }
}

fn model_of(settings: &cv_domain::Settings, kind: ProviderKind, slot: Slot) -> String {
    match slot {
        Slot::Main => settings.ai.model(kind).to_owned(),
        Slot::Job(job) => settings.ai.task_models(kind).get(job).to_owned(),
    }
}

/// Buffer name of the hand-typed model field.
fn model_buffer(kind: ProviderKind, slot: Slot) -> &'static str {
    match slot {
        Slot::Main => match kind {
            ProviderKind::Anthropic => "model_anthropic",
            ProviderKind::OpenAi => "model_openai_cloud",
            ProviderKind::Mistral => "model_mistral",
            ProviderKind::Ollama => "ollama_model",
            ProviderKind::OpenAiCompatible => "openai_model",
        },
        // The field is reset to the setting whenever it is not being typed in, so one buffer
        // per job serves every provider.
        Slot::Job(AiJob::Dictation) => "model_job_dictation",
        Slot::Job(AiJob::Summary) => "model_job_summary",
        Slot::Job(AiJob::Chat) => "model_job_chat",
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
    /// The provider's main model (job rows only).
    Main,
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
/// button and the loading / error state. Typing a name by hand shows a text field. A job row
/// starts with "Main model".
fn model_row(
    ui: &mut Ui,
    app: &mut CraftApp,
    view: &mut SettingsView,
    t: &Tokens,
    kind: ProviderKind,
    slot: Slot,
    label: &str,
) {
    let current = model_of(&app.settings, kind, slot);
    let manual = view.manual_model.contains(&(kind, slot));
    let other = app.t("settings-model-other");
    let mut options: Vec<(ModelChoice, String)> = Vec::new();
    if let Slot::Job(_) = slot {
        let main = app.settings.ai.model(kind).trim().to_owned();
        let text = if main.is_empty() {
            app.t("settings-task-model-main")
        } else {
            app.t_args("settings-task-model-main-named", &[("model", main.into())])
        };
        options.push((ModelChoice::Main, text));
    }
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
    } else if current.is_empty() && slot != Slot::Main {
        ModelChoice::Main
    } else {
        ModelChoice::Model(current.clone())
    };
    let hint = app.t("settings-model-hint");
    let loading = matches!(&app.state.ai_models, AiModels::Loading(k) if *k == kind);
    let failure = match &app.state.ai_models {
        AiModels::Failed(k, failure) if *k == kind => Some(*failure),
        _ => None,
    };
    // Job rows share the list of the main row: only that one offers to refresh it.
    let listable = kind != ProviderKind::OpenAiCompatible && slot == Slot::Main;
    let can_list = app.state.api_keys.get(kind);
    let salt = match slot {
        Slot::Main => 0_u8,
        Slot::Job(AiJob::Dictation) => 1,
        Slot::Job(AiJob::Summary) => 2,
        Slot::Job(AiJob::Chat) => 3,
    };
    let (picked, typed, refresh) = widgets::form_row(ui, t, label, None, |ui, id| {
        let picked = widgets::dropdown(ui, ("model", kind as u8, salt), label, &selected, &options);
        let mut typed = None;
        if manual {
            let (response, done) = text_field(
                ui,
                &mut view.buffers,
                model_buffer(kind, slot),
                &current,
                &hint,
            );
            response.labelled_by(id);
            typed = done;
        }
        let mut refresh = false;
        if listable {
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
        }
        (picked, typed, refresh)
    });
    match picked {
        Some(ModelChoice::Other) => {
            if !view.manual_model.contains(&(kind, slot)) {
                view.manual_model.push((kind, slot));
            }
            view.buffers.remove(model_buffer(kind, slot));
        }
        Some(choice) => {
            view.manual_model.retain(|k| *k != (kind, slot));
            view.buffers.remove(model_buffer(kind, slot));
            let name = match choice {
                ModelChoice::Model(name) => name,
                _ => String::new(),
            };
            app.edit_settings(|s| set_model(s, kind, slot, name));
        }
        None => {}
    }
    if let Some(name) = typed {
        app.edit_settings(|s| set_model(s, kind, slot, name.trim().to_owned()));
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
    let label = app.t("settings-model-main");
    model_row(ui, app, view, t, kind, Slot::Main, &label);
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
    let label = app.t("settings-model-main");
    model_row(ui, app, view, t, ProviderKind::Ollama, Slot::Main, &label);
}

fn openai_fields(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let (url, model) = (
        app.settings.ai.openai.base_url.clone(),
        app.settings.ai.openai.model.clone(),
    );
    let (url_label, model_label) = (app.t("settings-base-url"), app.t("settings-model-main"));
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
    fn each_provider_and_job_edits_its_own_model() {
        let mut settings = cv_domain::Settings::default();
        let slots = [
            Slot::Main,
            Slot::Job(AiJob::Dictation),
            Slot::Job(AiJob::Summary),
            Slot::Job(AiJob::Chat),
        ];
        for (i, kind) in ALL.into_iter().enumerate() {
            for (j, slot) in slots.into_iter().enumerate() {
                set_model(&mut settings, kind, slot, format!("model-{i}-{j}"));
            }
        }
        for (i, kind) in ALL.into_iter().enumerate() {
            for (j, slot) in slots.into_iter().enumerate() {
                assert_eq!(model_of(&settings, kind, slot), format!("model-{i}-{j}"));
            }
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
        let mut names: Vec<_> = ALL
            .into_iter()
            .map(|kind| model_buffer(kind, Slot::Main))
            .chain(
                AiJob::ALL
                    .into_iter()
                    .map(|job| model_buffer(ALL[0], Slot::Job(job))),
            )
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ALL.len() + AiJob::ALL.len());
    }
}
