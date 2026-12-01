//! Help › diagnostic: copies a short technical report (version, Mac, states, settings as
//! switches and numbers, last lines of the diagnostic log) to paste in a message when something
//! goes wrong, and shows the log file in the Finder. Nothing is sent anywhere.

use egui::Ui;

use crate::app::CraftApp;
use crate::theme::Tokens;
use crate::widgets;

/// "Copied" feedback id of the button.
const COPY_DIAGNOSTIC: i64 = -900;
/// Log lines included in the report.
const LOG_LINES: usize = 150;

pub fn show(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    widgets::card(ui, t, |ui| {
        ui.label(app.t("settings-diagnostic-help"));
        ui.add_space(crate::theme::space::S);
        ui.horizontal_wrapped(|ui| {
            let label = if app.is_copied(ui.ctx(), COPY_DIAGNOSTIC) {
                app.t("common-copied")
            } else {
                app.t("settings-diagnostic-copy")
            };
            if ui
                .add(widgets::secondary_button(t, &label).icon(crate::icons::Icon::Copy))
                .clicked()
            {
                let text = report(app);
                app.copy_text(ui.ctx(), COPY_DIAGNOSTIC, &text);
            }
            let log = cv_storage::diagnostic::log_file(&app.shared.paths);
            if ui
                .add_enabled(
                    log.is_file(),
                    widgets::secondary_button(t, &app.t("settings-diagnostic-reveal"))
                        .icon(crate::icons::Icon::Window),
                )
                .clicked()
            {
                cv_platform_macos::shell::reveal_in_finder(&log);
            }
        });
    });
}

/// The report. Closed list: nothing typed or said by the user, no name, address or key, and no
/// message from an AI provider. Free text of the settings only shows as set or not.
fn report(app: &CraftApp) -> String {
    let s = &app.state;
    let c = &app.settings;
    let (d, m) = (&c.dictation, &c.meetings);
    let set = |text: &str| if text.trim().is_empty() { "no" } else { "yes" };
    let lines = cv_storage::diagnostic::tail(&app.shared.paths, LOG_LINES);
    let ai = match &s.ai {
        Some(cv_domain::app::AiTask::Failed { kind }) => format!("failed {kind:?}"),
        other => format!("busy or done: {}", other.is_some()),
    };
    let mut out = vec![
        "VoiceCraft diagnostic".to_owned(),
        format!(
            "Version {} · macOS {} · {}",
            app.shared.app_version,
            cv_platform_macos::shell::macos_version(),
            std::env::consts::ARCH
        ),
        format!(
            "Speech model: {:?} ({:?}); installed: {:?}",
            s.model, c.transcription_model, s.installed_models
        ),
        format!(
            "Permissions: microphone {:?}, accessibility {:?}, system audio {:?}; shortcut active: {}",
            s.mic_permission,
            s.accessibility_permission,
            s.system_audio_permission,
            s.hotkey_active
        ),
        format!(
            "Now: dictation {:?}, meeting {}, file {}, re-transcription {}, AI {ai}",
            s.dictation,
            s.meeting.is_some(),
            s.file_job.is_some(),
            s.retranscription.is_some(),
        ),
        String::new(),
        "Settings:".to_owned(),
        format!(
            "language {:?}, theme {:?}, dock {}, onboarding done {}, first name set: {}",
            c.ui_language,
            c.theme,
            c.show_in_dock,
            c.onboarding_done,
            set(&c.user_name)
        ),
        format!(
            "dictation: mode {:?}, own microphone {}, sensitivity {:?}, copy only {}, space {}, \
             clean-up {}, voice commands {}, numbers {}, AI clean-up {}, Enter {:?}, lower volume \
             {}, preview {}, pill {} {:?}, limit {} s, languages {}",
            d.mode,
            d.microphone_uid.is_some(),
            d.sensitivity,
            d.copy_only,
            d.add_space_after_paste,
            d.light_cleanup,
            d.voice_commands,
            d.numbers_to_digits,
            d.ai_cleanup,
            d.press_enter,
            d.lower_volume,
            d.live_preview,
            d.show_resting_pill,
            d.pill_position,
            d.max_duration_secs,
            d.dictation_languages.len()
        ),
        format!(
            "meetings: system audio {}, calls {}, speakers {}, my voice {}, keep audio {} ({:?} \
             days), panel {}, own questions {}, automatic summary {}",
            m.capture_system_audio,
            m.detect_calls,
            m.identify_speakers,
            m.learn_my_voice,
            m.keep_audio,
            m.audio_retention_days,
            m.open_panel,
            m.chat_suggestions.is_some(),
            match c.auto_summary() {
                cv_domain::AutoSummary::Off => "off",
                cv_domain::AutoSummary::NeedsConsent(_) => "waiting for an agreement",
                cv_domain::AutoSummary::Allowed => "allowed",
            }
        ),
        format!(
            "AI: provider {:?}, key present {}, online {}",
            c.ai.provider,
            s.api_keys.get(c.ai.provider),
            c.ai.online_service().is_some()
        ),
        format!(
            "history: {} {:?}; updates: check {}, install {}",
            c.history.enabled, c.history.retention, c.updates.auto_check, c.updates.auto_install
        ),
        String::new(),
        format!("Log (last {} lines):", lines.len()),
    ];
    out.extend(lines);
    out.push(String::new());
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::app::{DictationNotice, SharedState};
    use std::sync::{Arc, OnceLock, RwLock};

    #[test]
    fn the_report_holds_nothing_the_user_typed_or_said() {
        const SECRET: &str = "SECRET-Claire";
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = cv_storage::AppPaths::new(tmp.path());
        let storage = Arc::new(cv_storage::Storage::open(&paths).expect("db"));
        std::fs::create_dir_all(paths.logs()).expect("logs");
        std::fs::write(
            cv_storage::diagnostic::log_file(&paths),
            format!("2026-11-29 12:00:00Z crash: thread x stopped at a.rs:1: {SECRET}\n"),
        )
        .expect("log");
        // Every text of the settings becomes the secret.
        let text = || SECRET.to_owned();
        let mut c = cv_domain::Settings {
            user_name: text(),
            ..Default::default()
        };
        c.dictation.microphone_uid = Some(text());
        c.dictation.dictation_languages = vec![text()];
        c.meetings.chat_suggestions = Some(vec![text()]);
        c.meetings.auto_summary_consent = Some(text());
        c.meetings.summary_language = cv_domain::SummaryLanguage::Code(text());
        c.ai.provider = cv_domain::ProviderKind::OpenAiCompatible;
        c.ai.openai.base_url = format!("https://{SECRET}/v1");
        c.ai.openai.model = text();
        c.ai.openai.keychain_account = text();
        c.ai.ollama.base_url = text();
        c.ai.ollama.model = text();
        c.ai.mistral.model = text();
        c.ai.anthropic.model = text();
        c.ai.openai_cloud.model = text();
        let state = SharedState::default();
        state.update(|s| {
            s.ai_error_detail = Some(text());
            s.dictation_preview = text();
            s.call_suggestion = Some(text());
            s.notice = Some((DictationNotice::Pasted, 1));
            s.ai = Some(cv_domain::app::AiTask::AnsweringAll { partial: text() });
        });
        let (commands, _rx) = crossbeam_channel::unbounded();
        let app = CraftApp::new(crate::UiContext {
            storage,
            paths,
            state,
            commands,
            settings: Arc::new(RwLock::new(c)),
            egui_slot: Arc::new(OnceLock::new()),
            system_language: cv_i18n::Lang::En,
            app_version: "test",
        })
        .expect("app");
        let report = report(&app);
        assert!(report.contains("automatic summary waiting for an agreement"));
        assert!(report.contains("stopped at a.rs:1"));
        assert!(
            !report.to_lowercase().contains(&SECRET.to_lowercase()),
            "{report}"
        );
    }
}
