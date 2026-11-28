# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.0] - 2026-11-27

### Added

- Local dictation with Parakeet Ultra on the Neural Engine (permanent primary engine, first-launch download with progress, resume and SHA-256 verification).
- Push-to-talk shortcut with three modes, paste into the active app with clipboard restore, English voice commands and light clean-up, vocabulary replacements.
- History with search, multi-select delete and delete all.
- Meetings with microphone and system audio, live transcription, mute, stop only from the meeting view, floating panel.
- AI summaries (Ollama, OpenAI-compatible) with customisable prompt, three presets, summary language.
- Merging meetings with a chosen prompt.
- Settings in six tabs.
- English and French interface.
- Light and dark themes.
- Automatic updates with Sparkle (EdDSA signatures, never during a recording).
- Meeting view in four tabs (transcript, summary, my notes, chat), with questions about a meeting answered by the AI and kept with it; summaries rendered as formatted text.
- Discreet meeting pill (a small waveform, timer on hover); clicking it brings back the floating meeting panel.

### Fixed

- Meetings now hear the other participants: the System Audio Recording permission is requested and shown (onboarding, Settings › Permissions, a warning in the floating panel); without it macOS only provided silence.
- System audio is captured at the output device's real sample rate (it was read as 48 kHz on 44.1 kHz speakers, slowing the other participants down).
- With speakers, lines picked up twice (the other participants heard by the microphone) are filtered out.
- About page with third-party licences.
