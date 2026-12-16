//! VoiceCraft — local dictation and meeting notes for macOS.
//!
//! `voicecraft` starts the app. `voicecraft --transcribe-file <16k-mono.wav>` prints a
//! transcription (development and support tool). `voicecraft --mcp` serves the data to AI apps
//! (see `mcp.rs`).
#![forbid(unsafe_code)]

mod core;
mod mcp;
mod updates;

use std::process::ExitCode;
use std::sync::{Arc, OnceLock, RwLock};

use anyhow::Context as _;
use cv_domain::app::SharedState;
use cv_domain::{Activity, Settings};
use cv_i18n::{I18n, Lang};
use cv_llm::{DefaultPrompts, PromptLang, SeedKind, seeds};
use cv_platform_macos::shell;
use cv_storage::{AppPaths, PromptKind, Storage, load_settings};
use cv_ui::egui;

use crate::core::engine::Engine;
use crate::core::{Repaint, Services, command_channel, ui_lang};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("--transcribe-file") => transcribe_file(args.get(1)),
        // Started by an AI app (Claude…): reads the data, no window, nothing on stdout but
        // protocol messages.
        Some("--mcp") => mcp::run(),
        _ => run_app(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("voicecraft: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Writes the built-in prompts (default, presets) on first launch, in the UI language.
/// Existing rows edited by the user are left untouched; those still holding the built-in text
/// of an earlier version get the current one.
fn seed_prompts(storage: &Storage, i18n: &I18n, lang: Lang) {
    let plang = match lang {
        Lang::Fr => PromptLang::Fr,
        Lang::En => PromptLang::En,
    };
    for seed in seeds(plang) {
        let kind = match seed.kind {
            SeedKind::Summary => PromptKind::Summary,
            SeedKind::Merge => PromptKind::Merge,
            SeedKind::Ask => PromptKind::Ask,
        };
        let Ok(id) = storage.upsert_seed(
            kind,
            seed.preset_key,
            &i18n.t(seed.name_key),
            seed.body,
            seed.is_default,
        ) else {
            continue;
        };
        if let Ok(stored) = storage.get_prompt(id)
            && let Some(current) = DefaultPrompts::upgrade(seed.preset_key, &stored.body)
        {
            let _ = storage.reset_prompt_body(id, current);
        }
    }
}

fn run_app() -> anyhow::Result<()> {
    if shell::reopen_as_own_app() {
        return Ok(());
    }
    let paths = AppPaths::default_root().context("home folder")?;
    paths
        .migrate_legacy_root()
        .context("moving data from the former app name")?;
    paths.ensure_dirs().context("data folder")?;
    start_diagnostic_log(&paths);
    let storage = Arc::new(Storage::open(&paths).context("database")?);
    let settings: Settings = load_settings(&paths).unwrap_or_default();
    let system_lang = Lang::from_locale(&shell::preferred_language());
    let lang = ui_lang(&settings, system_lang);
    let i18n = I18n::new(lang).context("translations")?;
    seed_prompts(&storage, &i18n, lang);

    let activity = Activity::new();
    let state = SharedState::default();
    let (commands, command_rx) = command_channel();
    let egui_slot: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
    let slot = egui_slot.clone();
    let repaint: Repaint = Arc::new(move || {
        if let Some(ctx) = slot.get() {
            ctx.request_repaint();
        }
    });
    let settings = Arc::new(RwLock::new(settings));
    let services = Services {
        storage: storage.clone(),
        paths: paths.clone(),
        state: state.clone(),
        settings: settings.clone(),
        activity: activity.clone(),
        engine: Engine::spawn(activity)?,
        i18n: Arc::new(RwLock::new(i18n)),
        system_lang,
        repaint,
        commands: commands.clone(),
    };

    updates::start(&services);
    core::Core::start(services, command_rx)?;

    cv_ui::run(cv_ui::UiContext {
        storage,
        paths,
        state,
        commands,
        settings,
        egui_slot,
        system_language: system_lang,
        app_version: VERSION,
    })
    .map_err(|e| anyhow::anyhow!("{e}"))
}

/// Opens the diagnostic log and records crashes in it: the thread and the place only. The message is
/// left out, it can quote the text being processed.
fn start_diagnostic_log(paths: &AppPaths) {
    use cv_storage::diagnostic::log;
    cv_storage::diagnostic::init(paths);
    log(
        "app",
        &format!(
            "VoiceCraft {VERSION} started (macOS {}, {})",
            shell::macos_version(),
            std::env::consts::ARCH
        ),
    );
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        log(
            "crash",
            &format!("thread {} stopped at {place}", thread.name().unwrap_or("?")),
        );
        default_hook(info);
    }));
}

#[allow(clippy::print_stdout)] // command-line tool: the transcription is the output
fn transcribe_file(path: Option<&String>) -> anyhow::Result<()> {
    let path = path.context("usage: voicecraft --transcribe-file <16 kHz mono wav>")?;
    let mut reader = hound::WavReader::open(path).context("cannot open the WAV file")?;
    let spec = reader.spec();
    anyhow::ensure!(
        spec.channels == 1 && spec.sample_rate == 16_000,
        "the file must be 16 kHz mono"
    );
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.map(|v| f32::from(v) / 32768.0))
        .collect::<Result<_, _>>()?;
    let paths = AppPaths::default_root()?;
    let store = cv_models::ModelStore::new(paths.models());
    let settings = cv_storage::load_settings(&paths).unwrap_or_default();
    let dir = store.dir(core::model::spec_of(settings.transcription_model));
    let engine = Engine::spawn(Activity::new())?;
    engine.load(dir).map_err(|e| anyhow::anyhow!(e))?;
    let words = engine
        .transcribe(samples, core::engine::Priority::Dictation)
        .recv()?
        .map_err(|e| anyhow::anyhow!(e))?;
    println!("{}", cv_transcription::tokenizer::join_words(&words));
    Ok(())
}
