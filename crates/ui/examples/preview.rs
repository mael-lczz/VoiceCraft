//! Manual preview of the main window with fake data.
//!
//! `cargo run -p cv-ui --example preview` shows the main layout;
//! add `-- onboarding` to start in the onboarding.

use std::sync::{Arc, OnceLock, RwLock};

use cv_domain::Settings;
use cv_domain::app::{ModelState, Permission, SharedState};
use cv_i18n::Lang;
use cv_storage::{AppPaths, NewHistoryEntry, Storage};
use cv_ui::UiContext;

fn main() -> anyhow_free::Result {
    let dir = tempfile::tempdir()?;
    let paths = AppPaths::new(dir.path());
    paths.ensure_dirs()?;
    let storage = Arc::new(Storage::open(&paths)?);

    let samples = [
        (
            "Bonjour, ceci est un test de dictée.",
            "bonjour ceci est un test de dictee",
        ),
        (
            "Remind me to send the invoice to Claire tomorrow morning.",
            "Remind me to send the invoice to Claire tomorrow morning.",
        ),
        (
            "A longer dictation that wraps over several lines so that the two-line ellipsis in the list can be checked: the quick brown fox jumps over the lazy dog, again and again, until the text is long enough to be cut.",
            "a longer dictation",
        ),
    ];
    for i in 0..30_i64 {
        let (text, raw) = samples[(i % 3) as usize];
        storage.add_history(NewHistoryEntry {
            created_at_ms: 1_760_000_000_000 + i * 3_600_000,
            text: text.to_owned(),
            raw_text: raw.to_owned(),
            engine: "parakeet".to_owned(),
            language: Some("en".to_owned()),
            duration_ms: 4_000,
            target_app: None,
            pasted: true,
        })?;
    }
    storage.add_vocab("craft voice", "CraftVoice")?;
    storage.add_vocab("parakeet", "Parakeet")?;

    let onboarding = std::env::args().any(|a| a == "onboarding");
    let settings = Settings {
        onboarding_done: !onboarding,
        ..Settings::default()
    };
    let state = SharedState::default();
    state.update(|s| {
        s.model = ModelState::Downloading {
            downloaded: 253_000_000,
            total: 632_000_000,
        };
        s.mic_permission = Permission::Granted;
        s.accessibility_permission = Permission::NotAsked;
    });
    let (commands, _receiver) = crossbeam_channel::unbounded();

    cv_ui::run(UiContext {
        storage,
        paths,
        state,
        commands,
        settings: Arc::new(RwLock::new(settings)),
        egui_slot: Arc::new(OnceLock::new()),
        system_language: Lang::En,
        app_version: "0.1.0-preview",
    })?;
    Ok(())
}

/// Minimal error alias so the example needs no extra dependency.
mod anyhow_free {
    pub type Result = std::result::Result<(), Box<dyn std::error::Error>>;
}
