//! Manual preview of the main window with fake data.
//!
//! `cargo run -p cv-ui --example preview` shows the main layout;
//! add `-- onboarding` to start in the onboarding.

use std::sync::{Arc, OnceLock, RwLock};

use cv_domain::Settings;
use cv_domain::app::{AiModels, FailureKind, ModelState, Permission, SharedState, ShortcutCapture};
use cv_domain::settings::ProviderKind;
use cv_i18n::{I18n, Lang};
use cv_llm::{PromptLang, SeedKind};
use cv_storage::{
    AppPaths, MeetingStatus, NewHistoryEntry, NewMeeting, NewSegment, PromptKind, SegmentSource,
    Storage,
};
use cv_ui::UiContext;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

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
            created_at_ms: now_ms() - (30 - i) * 3_600_000 * 3,
            text: text.to_owned(),
            raw_text: raw.to_owned(),
            engine: "parakeet".to_owned(),
            language: Some("en".to_owned()),
            duration_ms: 4_000,
            target_app: None,
            pasted: true,
            audio_path: None,
        })?;
    }
    storage.add_vocab("voice craft", "VoiceCraft")?;
    storage.add_vocab("parakeet", "Parakeet")?;

    seed_prompts(&storage)?;
    seed_meetings(&storage, &paths)?;

    let onboarding = std::env::args().any(|a| a == "onboarding");
    let mut settings = Settings {
        onboarding_done: !onboarding,
        ..Settings::default()
    };
    // VOICECRAFT_PREVIEW_AI_CLEANUP=1 shows the AI clean-up options (Settings > AI and MCP).
    settings.dictation.ai_cleanup = std::env::var_os("VOICECRAFT_PREVIEW_AI_CLEANUP").is_some();
    // VOICECRAFT_PREVIEW_SCALE=small|large|xl shows another interface size.
    settings.ui_scale = match std::env::var("VOICECRAFT_PREVIEW_SCALE").as_deref() {
        Ok("small") => cv_domain::settings::UiScale::Small,
        Ok("large") => cv_domain::settings::UiScale::Large,
        Ok("xl") => cv_domain::settings::UiScale::ExtraLarge,
        _ => cv_domain::settings::UiScale::Medium,
    };
    // VOICECRAFT_PREVIEW_PROVIDER=anthropic|openai|mistral|ollama|compatible|anthropic-error
    // selects a provider with a fake key and model list (Settings > AI and MCP).
    let provider_preview = std::env::var("VOICECRAFT_PREVIEW_PROVIDER").ok();
    let provider = provider_preview.as_deref().map(|name| match name {
        "openai" => ProviderKind::OpenAi,
        "mistral" => ProviderKind::Mistral,
        "ollama" => ProviderKind::Ollama,
        "compatible" => ProviderKind::OpenAiCompatible,
        _ => ProviderKind::Anthropic,
    });
    if let Some(kind) = provider {
        settings.ai.provider = kind;
    }
    let state = SharedState::default();
    state.update(|s| {
        s.model = ModelState::Downloading {
            downloaded: 253_000_000,
            total: 632_000_000,
        };
        s.mic_permission = Permission::Granted;
        s.accessibility_permission = Permission::NotAsked;
        // VOICECRAFT_PREVIEW_CAPTURE=listening shows the shortcut recorder waiting for keys.
        if let Some(kind) = provider {
            s.api_keys.set(kind, true);
            if provider_preview.as_deref() == Some("anthropic-error") {
                s.ai_models = AiModels::Failed(kind, FailureKind::AiBilling);
                s.ai_error_detail =
                    Some("Your credit balance is too low to access the API.".to_owned());
                s.ai_test = Some(Some(Err(FailureKind::AiBilling)));
            } else {
                let models = [
                    "claude-opus-5-5",
                    "claude-sonnet-5-5",
                    "gpt-5",
                    "mistral-medium-latest",
                ];
                s.ai_models =
                    AiModels::Loaded(kind, models.iter().map(|m| (*m).to_owned()).collect());
            }
        }
        if std::env::var("VOICECRAFT_PREVIEW_CAPTURE").as_deref() == Ok("listening") {
            s.shortcut_capture = ShortcutCapture::Listening;
        }
    });
    let (commands, _receiver) = crossbeam_channel::unbounded();

    cv_ui::run(UiContext {
        storage,
        paths,
        state,
        commands,
        settings: Arc::new(RwLock::new(settings)),
        egui_slot: Arc::new(OnceLock::new()),
        system_language: preview_lang(),
        app_version: "0.1.0-preview",
    })?;
    Ok(())
}

/// Built-in prompts, as the app seeds them on first launch.
fn seed_prompts(storage: &Storage) -> Result<(), Box<dyn std::error::Error>> {
    let i18n = I18n::new(preview_lang())?;
    let plang = if preview_lang() == Lang::Fr {
        PromptLang::Fr
    } else {
        PromptLang::En
    };
    for seed in cv_llm::seeds(plang) {
        let kind = match seed.kind {
            SeedKind::Summary => PromptKind::Summary,
            SeedKind::Merge => PromptKind::Merge,
            SeedKind::Ask => PromptKind::Ask,
        };
        storage.upsert_seed(
            kind,
            seed.preset_key,
            &i18n.t(seed.name_key),
            seed.body,
            seed.is_default,
        )?;
    }
    Ok(())
}

/// Two finished meetings: one with a transcript and a summary, one still empty.
fn seed_meetings(storage: &Storage, paths: &AppPaths) -> Result<(), Box<dyn std::error::Error>> {
    let now = now_ms();
    let first = storage.create_meeting(NewMeeting {
        title: "Weekly product sync".to_owned(),
        started_at_ms: now - 90_000_000,
    })?;
    let lines = [
        (SegmentSource::Me, "Let's start with the release plan."),
        (
            SegmentSource::Them,
            "The beta is ready, we only wait for the legal review.",
        ),
        (
            SegmentSource::Me,
            "Good. Anna, can you send the notes to the team?",
        ),
        (
            SegmentSource::Them,
            "Yes, I will send them tomorrow morning.",
        ),
    ];
    for (index, (source, text)) in lines.into_iter().enumerate() {
        let start_ms = index as i64 * 20_000;
        storage.add_segment(NewSegment {
            meeting_id: first,
            source,
            start_ms,
            end_ms: start_ms + 15_000,
            text: text.to_owned(),
            speaker: None,
        })?;
    }
    storage.set_meeting_end(first, now - 90_000_000 + 1_800_000)?;
    storage.update_meeting_status(first, MeetingStatus::Done)?;
    storage.update_my_notes(first, "# Notes du projet\n\n## À retenir 📌\n- **Budget** : à *valider*\n  - sous-point avec `code`\n- Calendrier\n\n1. Cadrage\n2. Maquette\n3. Livraison\n\n---\n\n- [ ] Envoyer le devis\n- [x] Relire le contrat\n\n> Une citation utile\n\nTexte normal.")?;
    storage.set_summary(
        first,
        "# 📌 Overview\nA short sync on the **release plan** → the beta is ready ✅ and only waits for the *legal review* (≥ 2 days, ½ day of buffer).\n\n---\n\n## 🎬 **Formats**\n\n| **Criterion** | **Ad** | **Reel** |\n|---|---|---|\n| **Ratio** | 16:9 | **9:16** |\n| **Hook** | Free | **< 3 seconds** (the first image matters most, in a busy feed) |\n\n## 🗓 Decisions\n- The beta ships once the legal review is done.\n- [x] Slides sent 🎨\n- [ ] Budget ~~2 k~~ 3 k€\n\n## 🎯 Actions\n1. Anna sends the notes tomorrow morning, together with the full list of open legal questions, the updated release calendar and the slides from last week's customer review.\n2. Follow up with legal on Friday 👩‍🏫.\n   - Ask about the `privacy` section.\n\n```text\nlet x = 1;\n```\n> Quote 漢字 🇫🇷",
        None,
        Some("en"),
    )?;
    storage.add_chat_message(first, true, "Who sends the notes, and when?")?;
    storage.add_chat_message(
        first,
        false,
        "**Anna** sends the notes to the team **tomorrow morning**.\n\n- She agreed right after you asked her.\n- The legal follow-up is planned for Friday.",
    )?;

    let second = storage.create_meeting(NewMeeting {
        title: "Candidate interview".to_owned(),
        started_at_ms: now - 3_600_000,
    })?;
    storage.set_meeting_end(second, now - 1_800_000)?;
    storage.update_meeting_status(second, MeetingStatus::Done)?;
    // Three parts of a lecture this morning and their merge, framed together in the list.
    let mut parts = Vec::new();
    for (n, start_h) in [(1_i64, 6_i64), (2, 5), (3, 4)] {
        let started = now - start_h * 3_600_000;
        let part = storage.create_meeting(NewMeeting {
            title: format!("Lecture part {n}"),
            started_at_ms: started,
        })?;
        storage.set_meeting_end(part, started + 2_700_000)?;
        storage.update_meeting_status(part, MeetingStatus::Done)?;
        parts.push(part);
    }
    storage.create_merged_meeting("Lecture (merged)", &parts)?;
    // Folders, two marked moments, and a summary that could not be written.
    let work = storage.create_folder("Work")?;
    let lectures = storage.create_folder("Lectures")?;
    storage.move_to_folder(&[first, second], Some(work))?;
    storage.move_to_folder(&parts, Some(lectures))?;
    storage.add_mark(first, 35_000)?;
    storage.set_summary_error(second, Some("rate_limited"))?;
    // Silent recordings so the "Audio" tag, the recording card, the player and Settings
    // show something.
    for (id, bytes) in [(first, 42_000_000), (second, 18_500_000)] {
        let dir = paths.meeting_audio(id);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("recording.wav"), silent_wav(bytes))?;
    }
    Ok(())
}

/// A playable WAV file (16 kHz mono 16-bit silence) of about `bytes` bytes.
fn silent_wav(bytes: usize) -> Vec<u8> {
    let data = u32::try_from(bytes.saturating_sub(44) & !1).unwrap_or(u32::MAX - 1);
    let rate: u32 = 16_000;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1_u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out.resize(44 + data as usize, 0);
    out
}

/// Minimal error alias so the example needs no extra dependency.
mod anyhow_free {
    pub type Result = std::result::Result<(), Box<dyn std::error::Error>>;
}

/// `VOICECRAFT_PREVIEW_LANG=fr` shows the French interface.
fn preview_lang() -> Lang {
    match std::env::var("VOICECRAFT_PREVIEW_LANG").as_deref() {
        Ok("fr") => Lang::Fr,
        _ => Lang::En,
    }
}
