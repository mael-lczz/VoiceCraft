//! Automatic updates (Sparkle 2). Installation always waits until nothing is recording,
//! dictating or transcribing (see cv-updater).

use cv_domain::Settings;
use cv_platform_macos::shell;
use cv_platform_macos::sparkle::{self, SparkleHooks};
use cv_updater::{InstallDecision, request_install};

use crate::core::Services;

/// Starts Sparkle once the AppKit run loop is running. Without the framework (development
/// runs outside the .app) updates are simply unavailable.
pub fn start(sv: &Services) {
    let sv = sv.clone();
    shell::on_main_later(move |mtm| {
        let activity = sv.activity.clone();
        let sv_postpone = sv.clone();
        let sv_check = sv.clone();
        let hooks = SparkleHooks {
            postpone_install: Box::new(move |install| {
                let sv_done = sv_postpone.clone();
                let wrapped: Box<dyn FnOnce() + Send> = Box::new(move || {
                    sv_done.set_state(|s| s.update.waiting_for_idle = false);
                    install();
                });
                match request_install(&activity, wrapped) {
                    InstallDecision::InstallNow => false,
                    InstallDecision::Postponed => {
                        sv_postpone.set_state(|s| s.update.waiting_for_idle = true);
                        true
                    }
                }
            }),
            check_finished: Box::new(move || {
                sv_check.set_state(|s| {
                    s.update.checking = false;
                    s.update.last_check_ms = sparkle::last_check_ms();
                });
            }),
        };
        let started = sparkle::start(mtm, hooks);
        if let Err(e) = &started {
            eprintln!("craftvoice: updates unavailable: {e}");
        }
        if started.is_ok() {
            apply_preferences(&sv.settings());
            sv.set_state(|s| s.update.last_check_ms = sparkle::last_check_ms());
            // Development update test (see RELEASING.md): check right away, in the background.
            if std::env::var_os("CRAFTVOICE_DEV_UPDATE_CHECK").is_some() {
                sparkle::check_in_background();
            }
        }
    });
}

/// Mirrors Settings › General into Sparkle.
pub fn apply_preferences(settings: &Settings) {
    sparkle::set_preferences(settings.updates.auto_check, settings.updates.auto_install);
}

/// "Check now".
pub fn check_now() {
    sparkle::check_now();
}
