# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.7.0] - 2026-12-17

### Changed

- The floating meeting panel runs the whole height of the screen, against its right edge (same width, same behaviour).
- The title bar of the main window and of the floating panel blends into the interface: the window buttons sit on the sidebar and the content runs up to the top edge; the window still moves by its top edge.
- Selected meetings: the count in the dark bar ("✕ 6 selected") deselects them all in one click.

### Fixed

- "Move to…" in the dark bar of selected meetings was unreadable, in both themes.
- The app could stop during a meeting while the main window was on another desktop or covered by other windows.

## [0.6.3] - 2026-12-16

### Added

- Mark an important moment during a meeting: "★ Mark this moment" in the floating panel and on the meeting's page, or ⌃⌥M from any app. The last 30 seconds and the next 15 are highlighted in the transcript, and the summary makes sure to cover them (marked ★). A mark can be removed.
- Folders for meetings (a subject, a client, a project…): filter at the top of the list, create, rename and delete a folder (its meetings are kept), "Move to…" for the selected meetings, and a "Folder" choice on each meeting's page.
- The meeting pauses by itself when the Mac goes to sleep. On waking, and whenever a meeting is paused, the pill offers "Resume"; ✕ hides the offer, which comes back after 3 hours of pause.
- "Pause the meeting" / "Resume the meeting" in the menu bar.
- Your Vocabulary is given to the AI with summaries, merges and questions, so names and terms are spelt right ("Give my vocabulary to the AI", on by default, Settings › AI and MCP).

### Changed

- A summary that could not be written (automatic or asked for) is kept with the meeting: its page says why, with a "Try again" button, and the pill says so at once. This includes an automatic summary skipped because no API key was saved or another AI request was running.

## [0.6.2] - 2026-12-16

### Added

- Pause a meeting: "Pause" and "Resume" in the floating panel and on the meeting's page. While paused the microphone and the system audio are released, nothing is recorded and the Mac can sleep; the meeting stays open and goes on where it stopped. Paused time does not count in the meeting's length, its recording or the times of its lines. The pill shows "Meeting paused".
- A model for each AI task: tidying up dictations, meeting summaries and merges, questions about meetings. Each one uses the provider's main model unless another one is chosen (for example Mistral Medium for dictations and Mistral Large for summaries).

### Changed

- Settings: the MCP tab becomes "AI and MCP" and now holds every AI setting: provider, key, main model, model for each task, tidying up dictations (with the style for each kind of app), automatic summaries and their language.
- Built-in prompts: the AI no longer writes "Person 1", "Person 2", "Them" or "Me" in summaries, merges and answers. It names people only when their name is known, and otherwise writes "a participant", "the teacher", "the client"… The same rule is added to prompts you wrote. Built-in prompts you never edited are brought up to date at launch; edited ones are kept as they are.
- A meeting's end is now the end of its recording (before, the time its last line finished being transcribed).

## [0.6.1] - 2026-12-07

### Added

- Deleting dictations or meetings asks, in the confirmation box, whether to keep their statistics (on by default), with "Don't ask again". Kept statistics hold numbers only (date, words, duration, app, language, meeting times), never the text.
- Settings › My data › Statistics: what happens to the statistics of deleted items (ask every time, always keep, always erase) and "Reset my statistics", which starts the counters again from zero without touching dictations or meetings.

### Changed

- Meetings list: a merged meeting is now a frame around the meetings it was made from, with the merge as its header (number of parts and their total length).
- The automatic history clean-up keeps the statistics of the dictations it removes, unless "Always erase them" is chosen.
- Merged meetings no longer count in the statistics (their parts already do).

### Fixed

- Home and Statistics now refresh right after a deletion.

## [0.6.0] - 2026-12-07

### Added

- Meeting alerts in the pill and the main window: microphone cut and back, sound that can no longer be kept (full disk), passages that could not be transcribed, meeting not started because the voice model is not ready.
- A meeting whose microphone stops (unplugged, Bluetooth gone) looks for it again every two seconds and resumes on its own; what follows stays at the right time. The floating panel says so while it is missing.
- The Mac does not go to sleep by itself while a meeting records, a meeting is transcribed again or a file is transcribed (closing a laptop's lid still puts it to sleep).
- Quit (menu bar or ⌘Q) during a meeting asks first, then stops the meeting, keeps what was recorded and finishes the transcript before quitting.
- AI models that reason before answering: Mistral's (Magistral, Large 4…) are read, and the reasoning some local models write between `<think>` tags (Ollama, OpenAI-compatible servers) is left out of summaries and answers.

### Changed

- The microphone's sound is no longer kept in memory during a meeting (about 230 MB per hour before).
- Audio and video files are read and transcribed piece by piece: a long file no longer has to fit in memory.
- A passage the speech engine fails on is tried a second time.
- Home and Statistics no longer reload every dictation and meeting each time a meeting line is transcribed.
- Old safety copies (made before an upgrade or a restore) are cleared at startup: the three newest of each kind stay, and any less than 30 days old.

### Fixed

- Deleting an accented letter or an emoji in the meeting notes, with other accented letters after it on the line, could close the app.
- Mistral reasoning models (such as mistral-large-4) failed with "a problem occurred": their answers are a list of blocks, not a text.
- A meeting started without the voice model ready recorded but kept no line.
- A meeting started in the first seconds after relaunching the app following a crash could be taken for the unfinished one and closed while recording.

## [0.5.0] - 2026-12-02

### Added

- Double tap on the dictation shortcut for a continuous dictation, without holding the key; one more press stops it ("Hold, or double tap" mode).
- Settings › MCP: AI apps such as Claude can read your meetings (and, if you allow it, your dictations) through the Model Context Protocol, to answer questions about them. Off by default, read only, never the audio or your chats with the AI; a button adds VoiceCraft to the Claude app, and the command or configuration can be copied for other apps.
- Interface size (Settings › General, or ⌘ + / ⌘ − / ⌘ 0): small, normal, large, very large.

### Changed

- Lighter interface: smaller buttons, titles, margins and corners; the page widens with the window (up to about 1,000 points).
- New installations: the dictation shortcut is the right Option key alone, in "Hold, or double tap" mode (⌥ Space was taken by other apps on many Macs); English voice commands and "Recognise my voice" start turned off. Existing settings are not changed.

### Fixed

- With a modifier key alone as the shortcut (right ⌥, fn), typing a character with it after a moment (like ⌥ + a key) left the dictation running after the key was released. It now ends: dropped within 1.5 s, else what was said is kept.

## [0.4.4] - 2026-12-01

### Changed

- The diagnostic is a closed list of states, switches and numbers: no text typed or said, name, question, address, key, nor message from the system or an AI provider (crash messages and provider errors could quote text in 0.4.0 to 0.4.3). Older log lines are cleaned when it is copied.
- Recordings are handed to macOS every second and forced onto the disk every ten seconds. Measured with a process killed on the spot: 0.1 to 0.7 s lost.

### Fixed

- A corrected transcript line kept showing its old text, and correcting it again could put that text back.
- Transcribing again (or recovering) a meeting whose recording is shorter than the meeting keeps the lines said after the end of the recording.

## [0.4.3] - 2026-11-30

### Added

- Voices are told apart in what the microphone hears too (lectures, people in the room), not only in the Mac's sound; all the voices are grouped once more at the end of the meeting. Merged meetings keep their speakers.
- "Recognise my voice" (Settings › Meetings): a voice print learnt from dictations, kept on this Mac, tells the user's lines from the others. "Forget my voice" erases it.
- "Open the floating panel when a meeting starts" (Settings › Meetings, on by default).
- Notes editor: lists (bullets, numbers, check boxes), quotes, titles, separators, bold, italic, struck and code are shown as they are typed; Return, Tab and Backspace follow the list; toolbar and shortcuts.
- Tables, check lists, code blocks, struck text and links in summaries and answers.

### Fixed

- Every pill and the floating panel stay on every desktop: a window hidden then shown again only came back on the current one.
- Voice prints of short lines (under about 7 s) looked like another person: short clips are repeated instead of completed with silence.
- Emojis show in colour, and every other character (symbols, any script) shows, in the whole app and in PDF exports (now written by macOS's text engine).
- Meeting notes are the same text in the main window and in the floating panel, at once.

## [0.4.2] - 2026-11-29

### Changed

- The floating meeting panel uses less energy: it redraws once a second (its recording dot blinks with the timer) instead of about 16 times a second. Measured during a meeting: 8.8 % → 6.9 % of one processor core with the panel open.
- Stop in the floating panel opens that meeting's page in the main window.
- The floating panel stays visible on every desktop (Space) and over full-screen apps.

## [0.4.1] - 2026-11-29

### Changed

- Updates are now published on GitHub (github.com/mael-lczz/VoiceCraft): the app finds new versions by itself, or with Settings › General › Check now.

## [0.4.0] - 2026-11-29

### Added

- Meeting recordings play inside the app: play/pause button, a seek bar to click or drag, elapsed and total time (meeting page and Settings › My data).
- Click the time of a transcript line to listen from that moment; the line being played is highlighted.
- Correct a transcript line (text and who said it); a corrected word can be added to the vocabulary in one click.
- Transcribe a meeting again from its recording (current model, vocabulary and settings; speakers worked out again).
- Summary written by itself at the end of a meeting or a transcribed file (Settings › Meetings, on by default).
- Light clean-up in French: hesitations ("euh", "heu") and words said twice by mistake are removed (words repeated on purpose, like "nous nous" or "très très", stay).
- Pill position: bottom left, centre or right (Settings › Dictation).
- Show VoiceCraft in the Dock (Settings › General); clicking its icon, or opening the app again from the Finder, brings the window back.
- Settings › General › Help: copy a diagnostic (version, state, technical log; never what was said) and show the log file.

### Fixed

- A meeting interrupted by a crash, a quit or the Mac turning off is finished at the next launch: its recording is repaired and transcribed.
- The vocabulary and the light clean-up now apply to meeting lines too, not only to dictations.
- Numbers and emphasis said twice ("twenty twenty", "very very") are no longer cut by the clean-up.
- The pill's background loop rests while nothing happens instead of waking up 30 times a second.

## [0.3.0] - 2026-11-28

### Added

- Live preview of the words in the pill while dictating (can be turned off).
- Speaker identification in meetings: the other participants become "Person 1", "Person 2"…, renamable.
- Notes and Chat tabs in the floating meeting panel.
- Meeting audio is kept (compressed, on this Mac): listen, export, delete one or all, retention; Settings › My data groups all personal data.
- PDF export of a meeting (summary, transcript or everything).
- Backup and restore of all data in one file.
- Global search (⌘K) across dictations, meetings and chats.
- Recent dictations in the menu bar, copied in one click.
- App folders shortcuts in Settings; install and uninstall speech models.

## [0.2.0] - 2026-11-28

### Added

- Your first name: asked at the start of onboarding, editable in Settings › General; replaces "Me" in meetings and tells the AI who you are.
- Icons in the sidebar and on the main buttons.
- Smart dictation: numbers written as digits, optional tidy-up by the AI with a tone per kind of app (email, messaging, notes, code), Enter after pasting, the Mac's volume lowered while you dictate (never during a meeting).
- A Files page to transcribe an audio or video file (drop zone), meetings titled with their date and time; meetings: ask questions about all your meetings at once, and an offer to record when a call starts.
- Open at login, all-time statistics on Home, history export (JSON, Markdown), and a toolbar on the resting pill (dictate, start a meeting, open VoiceCraft).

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
