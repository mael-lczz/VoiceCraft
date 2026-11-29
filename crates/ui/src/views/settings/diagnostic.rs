//! Help › diagnostic: copies a short technical report (version, Mac, states, settings without
//! personal details, last lines of the diagnostic log) to paste in a message when something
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

/// The report: no dictation, transcript, note, name or key in it.
fn report(app: &CraftApp) -> String {
    let s = &app.state;
    let mut settings = app.settings.clone();
    settings.user_name = if settings.user_name.trim().is_empty() {
        String::new()
    } else {
        "(given)".into()
    };
    let lines = cv_storage::diagnostic::tail(&app.shared.paths, LOG_LINES);
    let mut out = String::new();
    out.push_str("VoiceCraft diagnostic\n");
    out.push_str(&format!(
        "Version {} · macOS {} · {}\n",
        app.shared.app_version,
        cv_platform_macos::shell::macos_version(),
        std::env::consts::ARCH
    ));
    out.push_str(&format!(
        "Speech model: {:?} ({:?}); installed: {:?}\n",
        s.model, settings.transcription_model, s.installed_models
    ));
    out.push_str(&format!(
        "Permissions: microphone {:?}, accessibility {:?}, system audio {:?}; shortcut active: {}\n",
        s.mic_permission, s.accessibility_permission, s.system_audio_permission, s.hotkey_active
    ));
    out.push_str(&format!(
        "Now: dictation {:?}, meeting {}, file {}, re-transcription {}, AI {}\n",
        s.dictation,
        s.meeting.is_some(),
        s.file_job.is_some(),
        s.retranscription.is_some(),
        s.ai.is_some()
    ));
    if let Some(detail) = &s.ai_error_detail {
        out.push_str(&format!("Last AI error: {detail}\n"));
    }
    out.push_str("\nSettings:\n");
    out.push_str(&format!("{settings:#?}\n"));
    out.push_str(&format!("\nLog (last {} lines):\n", lines.len()));
    for line in lines {
        out.push_str(&line);
        out.push('\n');
    }
    out
}
