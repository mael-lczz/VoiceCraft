# ARCHITECTURE — VoiceCraft 0.1

VoiceCraft is a local dictation and meeting-notes app for macOS on Apple Silicon (macOS 14+). Everything is Rust. Choices referenced as Dn are in DECISIONS.md.

## 1. Workspace

```
voicecraft/
├── Cargo.toml                 workspace, shared lints (clippy::unwrap_used = deny, etc.)
├── app/                       crate `voicecraft` — the binary: wiring, startup, CLI
├── crates/
│   ├── domain/                cv-domain        shared types, ids, commands/events, Activity
│   ├── i18n/                  cv-i18n          Fluent bundles en/fr (locales/*.ftl)
│   ├── storage/               cv-storage       SQLite + settings.json, migrations, backups
│   ├── models/                cv-models        model catalog, download, resume, SHA-256
│   ├── audio/                 cv-audio         capture, resampling, levels, silence, long-audio segmenter
│   ├── transcription/         cv-transcription engine registry, Parakeet pipeline, TDT decoder, tokenizer, stitching
│   ├── llm/                   cv-llm           providers (Ollama, OpenAI-compatible), prompts, presets
│   ├── dictation/             cv-dictation     hotkey state machine, dictation session, text post-processing, paste decision
│   ├── meetings/              cv-meetings      meeting session, live segments, stop rules, merge
│   ├── updater/               cv-updater       update policy (defer while busy), settings, Sparkle driver trait
│   ├── platform-macos/        cv-platform-macos all FFI (objc2): CoreML, CoreAudio tap, event tap, paste, NSPanel, status item, Keychain, permissions, Sparkle
│   └── ui/                    cv-ui            eframe app, theme tokens, views, floating panel
├── packaging/                 Info.plist template, entitlements, icon
├── scripts/                   build-app.sh, release.sh, serve-test-feed.sh
└── docs/                      notes written during exploration (parakeet-model.md, …)
```

Dependency direction (no cycles): `domain`, `i18n` → `storage`, `models`, `llm`, `platform-macos` → `audio`, `transcription`, `updater` → `dictation`, `meetings` → `ui` → `app`.

Rules (D6): `#![forbid(unsafe_code)]` everywhere except `platform-macos`, which exposes only safe functions. No `unwrap`/`expect` outside tests. Libraries use `thiserror`; `app` uses `anyhow`.

## 2. Threads and messages (D17)

No async runtime. Each long-lived job has its own thread; threads talk through `crossbeam-channel`. Workers send `Event`s to the UI and call `egui::Context::request_repaint()`.

| Thread | Owns | Notes |
|---|---|---|
| **main** | eframe event loop, all AppKit objects (pill `NSPanel`, status-bar item, floating panel viewport, Sparkle) | AppKit is main-thread only. Other threads reach it through a main-thread dispatch helper in `platform-macos`. |
| **hotkey** | `CGEventTap` on its own `CFRunLoop` | Emits `KeyDown/KeyUp/FlagsChanged` for the configured shortcut and Esc; never blocks. |
| **audio callback** | CoreAudio real-time callback (mic via `cpal`; system audio via process tap) | No allocation, no locks: writes into a lock-free ring buffer (`rtrb`). |
| **engine** | CoreML models (one loaded copy) | Single job queue, two priorities: dictation first, meeting chunks second. Warm-up run at startup. |
| **dictation** | dictation state machine | Pulls audio, sends job to engine, post-processes, asks main thread to paste. |
| **meeting** | the active meeting session | Cuts live audio into segments, queues them, saves segments. |
| **llm** | one thread per running request | Blocking HTTP (`ureq`), streaming lines, cancellable. |
| **download** | model download | Progress events, resume, verification. |

`Activity` (in `cv-domain`) is a shared set of atomic counters (`recording`, `dictating`, `transcribing`). Every session holds an RAII guard that increments on start and decrements on drop, so a crash or early return can never leave the app "busy" forever. The updater reads it.

Storage: one `rusqlite::Connection` in WAL mode behind a `Mutex`, shared through `Arc<Storage>`. The UI reads directly (fast local queries); writes go through typed methods.

## 3. Transcription

### Engine registry
`EngineRegistry` always contains `EngineId::ParakeetUltra` as **primary**. The type has no API to remove, disable or replace it: `set_primary` does not exist, optional engines (Whisper, Apple Speech — v0.2) can only be added as `Secondary`. Settings that would name another primary are rejected on load and reset. Unit tests cover all three cases (remove, disable, replace).

### Parakeet Ultra pipeline (see docs/parakeet-model.md)
1. Audio → 16 kHz mono f32 (`rubato` resampler in `cv-audio`).
2. `Preprocessor.mlmodelc` → mel [1,128,1501] per 15 s window (shorter audio padded, true length passed).
3. `Encoder.mlmodelc` → [1,1024,188].
4. **TDT greedy decoding** (pure Rust, in `cv-transcription`, tested with a fake model):
   - for each encoder frame `t`: run `Decoder` with the last emitted token and its LSTM state (cached until a token is emitted), then `JointDecisionv3` → best token + best duration index;
   - non-blank token: emit it with its timestamp (`t × 80 ms`), update decoder state;
   - advance `t` by the predicted duration; a blank always advances by at least 1; a cap of symbols per frame prevents loops.
5. Tokens → text with the SentencePiece vocabulary (`▁` = word boundary), plus word timestamps.

CoreML is reached through `objc2-core-ml` in `platform-macos` (`MLModel`, `MLMultiArray`, compute units = CPU + Neural Engine). The exact tensor names and shapes are read from each model's `metadata.json` when implementing and recorded in docs/parakeet-model.md. Target: > 100× real time. A `voicecraft --transcribe-file <wav>` command measures speed.

### Long audio (meetings, long dictations)
The encoder takes a fixed 15 s window, so segments are **at most 15 s** (stricter than the brief's 30 s limit). The segmenter prefers a cut at the quietest point (energy-based silence detection) in the last 3 s of the window, with **1 s overlap**. Stitching aligns the last words of a window with the first words of the next (longest common run of normalized words, tolerant to a cut-off ending), keeps the first window's version of the shared words (the next window tends to capitalise them as a sentence start) with the next window's trailing punctuation, then continues with the next window. Without an alignment it splits at the middle of the overlap. Measured on 65 s of French speech: no duplicated or missing words at the seams, 182× real time.

## 4. Model download (`cv-models`)

- Catalog compiled into the app: repo, **pinned revision**, and for every file its path, size and SHA-256 (computed once from the pinned revision and committed).
- Source: `https://huggingface.co/FluidInference/parakeet-ultra-coreml/resolve/<rev>/<path>`.
- Writes to `models/parakeet-ultra/<rev>/…` as `*.part`, resumes with HTTP `Range`, checks free disk space before starting (needed size + 10 %), hashes while writing, renames only when the hash matches; a wrong hash deletes the file and reports an error (unit-tested).
- Errors are typed (`Offline`, `DiskFull`, `HashMismatch`, `Http`) so the UI shows a clear message for each.
- Models live in Application Support, never in the `.app`: updating the app never touches them. Switching to a new pinned revision downloads it next to the old one before deleting the old one.

## 5. Dictation (`cv-dictation`)

- Hotkey state machine: modes *hold or tap*, *hold only*, *toggle*; 300 ms threshold between a tap and a hold; Esc cancels. Pure logic, tested with timed event sequences.
- Session: start capture → stop → transcribe → post-process (vocabulary replacements, English-only light clean-up and voice commands, optional trailing space) → paste decision.
- Paste (main thread): remember the target app (PID) at start; put text on the pasteboard, check that the target app is still frontmost, then post ⌘V at the HID level (more reliable than posting to a PID) with the V key resolved from the current keyboard layout, restore the previous pasteboard after 750 ms. If the target app or field changed, Accessibility is missing or the pasteboard changed meanwhile: copy only and say so in the pill.
- Length limit: hard stop at a configurable maximum (default 10 min).

## 6. Meetings (`cv-meetings`)

- Two sources: microphone ("Me") and system audio ("Them", CoreAudio process tap, macOS 14.2+). Each source is cut into 3–15 s segments at pauses and queued to the engine; segments are saved as they arrive.
- **Stop rules** are encoded in types: the only way to stop is `MeetingCommand::Stop`, sent only by the Stop button of the meeting view (main window or floating panel). The pill sends `MeetingCommand::FocusWindow` on click, right-click and its VoiceOver action. Window-close events are not wired to the session at all. Any stop closes the floating panel. Tests check each path.
- Raw audio is kept until the meeting is fully transcribed, then deleted (D20).
- **Merge**: takes N meetings, orders them by start time, builds a new meeting whose transcript keeps the source boundaries, then asks the LLM to write the merged notes with the selected merge prompt. Originals are kept (D19). Batch delete always asks for confirmation.

## 7. AI providers and prompts (`cv-llm`)

- `Provider` trait: `complete(request, on_chunk, cancel) -> Result<String>`. v0.1: **Ollama** (`/api/chat`) and **OpenAI-compatible** (`/chat/completions`, key from Keychain). v0.2: Apple Intelligence (Swift bridge), built-in Qwen (llama.cpp), Claude Code CLI, Codex CLI — same trait, same prompts.
- Prompt composition is one function used by every provider: `system = (custom prompt or default) + language rule`. The **summary language rule is always appended**, even with a custom prompt. Long transcripts are condensed in parts first, then summarized.
- Prompts are rows in the `prompts` table, by kind (`summary`, `merge`, `ask`). Defaults are written by us and live in the i18n-independent `prompts/` folder of the crate; three summary presets (client report, team stand-up, interview) are copied into the table on first launch and stay editable; "restore default" rewrites the default text. Prompts are edited only in Settings › Prompts; the merge dialog only selects one (plus shortcuts "New prompt" and "Restore default").

## 8. Updates (`cv-updater` + `platform-macos`)

- **Sparkle 2** (Objective-C framework, MIT) is embedded in `Contents/Frameworks` and driven from Rust with objc2 (D18): `SPUStandardUpdaterController`, plus a Rust-defined delegate class.
- Delegate: `feedURLStringForUpdater:` returns the configured feed (D14); `updater:shouldPostponeRelaunchForUpdate:untilInvokingBlock:` and `updater:willInstallUpdateOnQuit:immediateInstallationBlock:` postpone while `Activity` is busy and run the stored block when it becomes idle, or the update installs at next launch. The decision itself is the pure function `UpdatePolicy::may_install(&Activity)`, unit-tested.
- Info.plist: `SUPublicEDKey` (EdDSA public key), `SUEnableAutomaticChecks` default on, `SUAutomaticallyUpdate` default off. Settings › General binds to the updater's `automaticallyChecksForUpdates`, `automaticallyDownloadsUpdates`, `checkForUpdates`, `lastUpdateCheckDate`.
- Sparkle refuses any update whose EdDSA signature does not match. The private key stays in the login Keychain (Sparkle's `generate_keys` default); exported copies are git-ignored; RELEASING.md explains backup.
- Release notes: one HTML file per language, linked with `xml:lang="en"` / `xml:lang="fr"` in the appcast.
- Migrations run at startup before anything opens the database, after a backup copy (`backups/`).

## 9. Data model

Folder: `~/Library/Application Support/VoiceCraft/`

```
voicecraft.sqlite      settings.json      models/parakeet-ultra/<rev>/…
backups/               meeting-audio/<meeting-id>/  (temporary, D20)
```

SQLite (`PRAGMA user_version` = schema version, migrations in order, each in a transaction):

| Table | Main columns |
|---|---|
| `history` | id, created_at, text, raw_text, engine, language, duration_ms, target_app, pasted (bool) |
| `meetings` | id, title, started_at, ended_at, status (recording/transcribing/done/failed), my_notes, summary, summary_prompt_id, summary_language, merged_from (JSON list of ids) |
| `meeting_segments` | id, meeting_id, source (me/them), start_ms, end_ms, text |
| `vocabulary` | id, phrase, replacement, created_at (max 200 rows) |
| `prompts` | id, kind, name, body, preset_key (nullable), is_default, created_at, updated_at |

`settings.json` (with `schema_version`): UI language (system/en/fr), theme (system/light/dark), hotkey and mode, microphone, input sensitivity, sounds and volume, paste options, history retention, selected summary prompt, summary language, provider config (no secrets), update preferences. Secrets (API keys) go to the Keychain.

## 10. Network

Only three callers may open connections, all with `ureq` + rustls or Sparkle:
1. `cv-models` → Hugging Face (model download).
2. `cv-llm` → the provider URL the user configured (Ollama is local by default).
3. Sparkle → the update feed and its archives.

No telemetry, no analytics, no crash reporting. A workspace test fails if any other crate depends on an HTTP client.

## 11. Interface (`cv-ui`)

- eframe with the **wgpu** (Metal) renderer and AccessKit (VoiceOver). Fonts: Instrument Serif and DM Sans (OFL-1.1), embedded; see docs/design.md.
- `theme.rs` holds every design token: colours for light and dark (warm paper tones, one accent), spacing scale, radii, type scale. No colour or size literal outside it.
- Main window: short sidebar (Home, Meetings, History, Vocabulary, Settings). All views keep a fixed frame and reserve space for their content, so switching tabs never flickers or jumps.
- Settings sub-tabs: General (incl. updates and About), Dictation, Meetings, Prompts (incl. Ask templates), History, Permissions.
- Pill: native non-activating `NSPanel` (D2) drawn with Core Animation layers from `platform-macos`; strings come from `cv-i18n`.
- Floating meeting panel: compact always-on-top egui viewport (D3) with "Open in VoiceCraft" and "All meetings".
- Full keyboard navigation (egui focus + explicit shortcuts), every control has an accessible label from the i18n files.
- No gradients, no decorative icons or animations, no marketing screens.

## 12. Swift exceptions

None in v0.1. Planned for v0.2: crate `swift-bridge-ai` for Apple Intelligence (Foundation Models has no Objective-C API), exposing a C interface. It will be justified here when added.

## 13. Packaging

`scripts/build-app.sh` builds the release binary, assembles `VoiceCraft.app` (Info.plist with bundle id `com.voicecraft.app`, `LSUIElement`, microphone/audio-capture usage strings in en/fr, Sparkle.framework), and signs ad hoc (D13). `scripts/release.sh` adds the archive and `generate_appcast`. Details in RELEASING.md.
