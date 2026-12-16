app-name = VoiceCraft
app-tagline = Local dictation and meeting notes.

search-open = Search
search-hint = Search dictations, meetings and chats…
search-intro = Type at least two letters. Everything is searched on this Mac: dictations, titles, summaries, notes, transcripts and chats.
search-none = No results.
search-keys = ↑ ↓ to choose · Enter to open · Esc to close
search-kind-dictation = Dictation
search-kind-meeting = Meeting
search-kind-summary = Summary
search-kind-notes = Notes
search-kind-transcript = Transcript
search-kind-chat = Chat
search-kind-all-chat = Chat (all meetings)
nav-home = Home
nav-meetings = Meetings
nav-files = Files
nav-history = History
nav-vocabulary = Vocabulary
nav-settings = Settings

common-ok = OK
common-cancel = Cancel
common-delete = Delete
common-confirm = Confirm
common-copy = Copy
common-close = Close
common-save = Save
common-retry = Retry
common-loading = Loading…
common-error-generic = Something went wrong.

settings-tab-general = General
settings-tab-dictation = Dictation
settings-tab-transcription = Transcription
settings-tab-meetings = Meetings
settings-tab-prompts = Prompts
settings-tab-data = My data
settings-tab-permissions = Permissions
settings-tab-ai = AI and MCP
mcp-intro = AI apps that speak the MCP protocol (Claude, ChatGPT, some editors) can read your meetings when you ask them, for example: “Summarize my chemistry lectures of the week”.
mcp-enabled = Let AI apps read VoiceCraft
mcp-enabled-hint = Meeting titles, summaries, notes and transcripts. VoiceCraft only reads: nothing is changed, and neither audio nor your chats with the AI are shared. What an app reads goes to its provider (Anthropic for Claude, OpenAI for ChatGPT…).
mcp-share-dictations = Share the dictation history too
mcp-share-dictations-hint = The text of your recent dictations. Off, they never appear, not even in a search.
mcp-last-access = Last read by an AI app: { $date }
mcp-never-accessed = No AI app has read VoiceCraft yet.
mcp-connect = Connect an app
mcp-claude-title = Claude (Mac app)
mcp-claude-missing = Claude is not installed on this Mac.
mcp-claude-not-added = VoiceCraft is not added to Claude yet.
mcp-claude-added = VoiceCraft is added to Claude. It reads nothing while the access above is off.
mcp-claude-add = Add to Claude
mcp-claude-remove = Remove from Claude
mcp-claude-done = Added. Quit and reopen Claude so it sees VoiceCraft.
mcp-claude-removed = Removed. Quit and reopen Claude.
mcp-claude-failed = Claude's settings file could not be changed (it may be damaged). Nothing was changed.
mcp-other-title = Other apps
mcp-other-help = For Claude Code, copy the command and paste it in a terminal. For another app, copy the configuration and add it to its MCP servers.
mcp-copy-command = Copy the Claude Code command
mcp-copy-config = Copy the configuration

history-count =
    { $count ->
        [one] { $count } dictation
       *[other] { $count } dictations
    }

common-copied = Copied
common-edit = Edit
datetime-format = %Y-%m-%d %H:%M
app-version = Version { $version }

placeholder-title = Not available yet
placeholder-body = This section is coming in a later update.
meetings-requested = Meeting { $id } was requested.

permission-mic-name = Microphone
permission-accessibility-name = Accessibility
permission-granted = Allowed
permission-denied = Denied in System Settings
permission-not-asked = Not requested yet
permission-unknown = Checking…
permission-allow = Allow
permission-open-settings = Open System Settings

model-unknown = Checking the speech model…
model-missing = The speech model is not downloaded yet.
model-download = Download
model-downloading = Downloading… { $done } of { $total } MB
model-verifying = Verifying the download…
model-loading = Loading the model…
model-ready = Ready. Speech recognition runs on this Mac.
model-failed-offline = No internet connection. Connect and try again.
model-failed-disk-full = Not enough disk space: { $needed } MB needed, { $available } MB available.
model-failed-corrupted = The downloaded file is damaged. Download it again.
model-failed-load = The model could not be loaded. Try again.
model-failed-other = The download failed. Try again.

home-model = Speech model
home-shortcut = Shortcut
home-mic-problem = Microphone access is missing, so dictation cannot record.
home-accessibility-problem = Accessibility access is missing, so text cannot be pasted into other apps.
home-recent = Recent dictations
home-recent-empty = No dictation yet.

history-search-hint = Search dictations
history-delete-all = Delete all history
history-export-json = Export as JSON
history-export-markdown = Export as Markdown
history-export-title = Dictation history
history-export-panel = Export the history
history-export-done = History exported.
history-export-failed = The history could not be exported.
history-select-all = Select all
history-clear-selection = Clear selection
history-retry = Retry
history-not-transcribed = Not transcribed: the audio is kept for 7 days, you can retry.
history-load-more = Load more
history-empty = No dictation in the history.
history-empty-search = No dictation matches this search.
history-show-original = Show original
history-hide-original = Hide original
history-select-row = Select the dictation of { $time }
history-showing = Showing the { $count } most recent
history-selected =
    { $count ->
        [one] { $count } dictation selected
       *[other] { $count } dictations selected
    }
history-delete-selected = Delete selected ({ $count })
history-confirm-selected-title =
    { $count ->
        [one] Delete { $count } dictation?
       *[other] Delete { $count } dictations?
    }
history-confirm-selected-body = This cannot be undone.
history-confirm-all-title = Delete all history?
history-confirm-all-body = Every dictation will be deleted permanently. This cannot be undone.

vocab-intro = Words and phrases that are replaced in your dictations.
vocab-counter = { $count } / { $max }
vocab-phrase-hint = Phrase
vocab-replacement-hint = Replacement
vocab-add = Add
vocab-empty = No entry yet.
vocab-error-full = The vocabulary is full ({ $max } entries maximum).
vocab-error-empty = The phrase cannot be empty.
vocab-error-duplicate = This phrase already exists.
vocab-confirm-delete-title = Delete “{ $phrase }”?
vocab-confirm-delete-body = This entry will be removed from the vocabulary.

onboarding-title = Set up VoiceCraft
onboarding-step-of = Step { $current } of { $total }
onboarding-step-name = Welcome
title-onboarding-name = Welcome, *shall we get acquainted?*
onboarding-name-intro = What's your first name? It replaces "Me" in meetings and helps the AI know who is speaking in summaries.
onboarding-name-note = Optional. It stays on this Mac and can be changed in Settings › General.
settings-smart-dictation = Smart dictation
settings-live-preview = Live preview in the pill
settings-live-preview-hint = The words recognised so far appear above the pill while you speak. The final text, pasted at the end, may differ slightly.
settings-numbers-to-digits = Write numbers as digits
settings-numbers-to-digits-hint = "twenty-five percent" becomes "25%" (English and French).
settings-ai-cleanup = Tidy up with AI
settings-ai-cleanup-hint = After each dictation, the AI reads the text before it is pasted: it removes "um"s and repetitions, fixes punctuation and adapts the tone to the app.
settings-ai-cleanup-how-title = How it works
settings-ai-cleanup-how = 1. You dictate: the text is first transcribed on your Mac, as usual.
    2. That text is sent to { $provider } (the provider chosen above), with the tone set for the app you are writing in.
    3. The corrected version is pasted. This usually adds one to three seconds.
    If the AI does not answer within 8 seconds, or its answer changes the text too much, your original text is pasted.
    With an online service (Claude, ChatGPT, Mistral), the dictated text leaves your Mac; with Ollama, everything stays local.
settings-apps-email-list = Mail, Outlook, Spark, Superhuman, Airmail, Mimestream. Gmail in a browser counts as "other apps".
settings-apps-chat-list = Messages, Slack, WhatsApp, Discord, Teams, Telegram, Signal, Messenger, Skype.
settings-apps-notes-list = Notes, Pages, Word, Notion, Obsidian, Bear, Drafts, Ulysses, Craft, TextEdit.
settings-apps-code-list = VS Code, Cursor, Zed, Xcode, JetBrains, Sublime Text, Terminal, iTerm, Warp, Ghostty, Claude.
settings-apps-other-list = Every other app, including browsers (Safari, Chrome, Arc…) and websites.
settings-lower-volume = Lower the Mac's volume while dictating
settings-lower-volume-hint = The sound goes down while you speak, then comes back. Never during a meeting, so you keep hearing the participants.
settings-style-natural = Natural
settings-style-formal = Formal
settings-style-casual = Casual
settings-apps-email = Tone in emails
settings-apps-chat = Tone in messaging apps
settings-apps-notes = Tone in notes and documents
settings-apps-code = Tone in code and the terminal
settings-apps-other = Tone in other apps
settings-press-enter = Press Enter after pasting
settings-press-enter-never = Never
settings-press-enter-chat = In messaging apps (sends the message)
settings-press-enter-always = Always
settings-open-at-login = Open VoiceCraft when the Mac starts
settings-open-at-login-failed = macOS did not accept the change. Try again from the app installed in Applications.
settings-open-at-login-approve = Approve it in System Settings › General › Login Items.
settings-transcription-intro = The model that turns your voice into text, for dictation and meetings. They all run on your Mac, offline, and are open source.
settings-transcription-more = More open-source models may be added here. A model downloads in the background: the one in use keeps working.
model-ultra-name = Parakeet Ultra
model-ultra-by = Moondream, based on NVIDIA Parakeet TDT 0.6B v3 · Core ML conversion by FluidInference
model-ultra-about = The best accuracy: post-trained to make fewer mistakes than the original in all its languages.
model-v3-name = Parakeet TDT 0.6B v3
model-v3-by = NVIDIA · Core ML conversion by FluidInference
model-v3-about = NVIDIA's original model. Slightly less accurate, but lighter to download and keep on disk.
model-languages-25 = 25 European languages, including English and French
model-facts = { $languages } · { $size } MB
model-licence = CC BY 4.0 licence and model card
model-tag-active = In use
model-tag-installed = Downloaded
model-tag-recommended = Recommended
model-install = Install
model-uninstall = Uninstall
model-uninstall-title = Uninstall { $name }?
model-uninstall-body = The model is removed from this Mac. You can install it again at any time (new download).
model-uninstall-switch-body = This is the model in use: VoiceCraft first switches to the other installed model, then removes this one. You can install it again at any time.
model-uninstall-last-body = This is the only installed model: without it, dictation and meetings stop working until you install one.
model-use = Use this model
model-downloading-mb = { $done } of { $total } MB
model-use-later = Available after the current dictation, meeting or transcription.
settings-backup = Backup
settings-backup-intro = Save everything in one file to keep it safe or to move to another Mac.
settings-backup-included = Included: meetings, history, vocabulary, prompts, chats and settings.
settings-backup-excluded = Not included: speech models (downloaded again on the new Mac), audio of untranscribed dictations, meeting audio and API keys (they stay in the Mac's Keychain, enter them again).
settings-backup-save = Save a backup…
settings-backup-restore = Restore a backup…
settings-backup-save-panel = Save a VoiceCraft backup
settings-backup-restore-panel = Choose a VoiceCraft backup
settings-backup-done = Backup saved.
settings-backup-failed = The backup could not be saved.
settings-backup-invalid = This file is not a valid VoiceCraft backup.
settings-backup-newer = This backup comes from a newer version of VoiceCraft. Update the app first.
settings-backup-restore-failed = The backup could not be restored. Your data was not changed.
settings-backup-confirm-title = Restore this backup?
settings-backup-confirm-body = This replaces everything in VoiceCraft ({ $meetings } meetings, { $history } dictations) with the backup made on { $date }. A safety copy of the current data is kept in the Safety copies folder, then VoiceCraft restarts.
settings-backup-confirm-yes = Restore and restart
settings-data-intro = Everything VoiceCraft keeps on this Mac, and what you can do with it: get it back, back it up, delete it. Nothing is sent anywhere else, except the text given to the AI provider you chose.
settings-data-history = Dictation history
settings-data-stats = Statistics
settings-deleted-stats = Statistics of deleted items
settings-deleted-stats-hint = When you delete dictations or meetings. The automatic history clean-up keeps the statistics, unless you choose “Always erase them”.
settings-deleted-stats-ask = Ask every time
settings-deleted-stats-keep = Always keep them
settings-deleted-stats-erase = Always erase them
settings-reset-stats = Reset my statistics
settings-reset-stats-title = Reset your statistics?
settings-reset-stats-body = The counters start again from zero from now on. Your dictations and meetings are not touched.
settings-reset-stats-confirm = Reset
settings-reset-stats-done = Statistics reset.
delete-stats-keep = Keep the statistics
delete-stats-keep-hint = Words, durations and apps still count. The text itself is erased.
delete-stats-remember = Don’t ask again
delete-stats-remember-hint = You can change this in Settings › My data.
delete-stats-kept-note = The statistics will be kept (Settings › My data).
delete-stats-erased-note = The statistics will be erased too (Settings › My data).
settings-folders = App folders
settings-folder-open = Open
settings-folder-data = Data
settings-folder-data-hint = Meetings, history, settings: everything VoiceCraft keeps on this Mac.
settings-folder-models = Speech models
settings-folder-models-hint = The downloaded Parakeet models (several hundred MB each).
settings-folder-models-open = Open the models folder
settings-folder-backups = Safety copies
settings-folder-backups-hint = Automatic copies of the database, made before each update of its data.
settings-folder-failed = Untranscribed dictations
settings-folder-failed-hint = Audio kept for 7 days so you can retry from the History.
settings-user-name = First name
settings-user-name-hint = Your first name
settings-user-name-help = Replaces "Me" in meetings and tells the AI who you are.
onboarding-step-permissions = Permissions
onboarding-step-model = Speech model
onboarding-step-try = Try it
onboarding-back = Back
onboarding-next = Next
onboarding-finish = Finish
onboarding-mic-why = Needed to record your voice.
onboarding-accessibility-why = Needed to paste the text into the app you are using.
onboarding-permissions-warning = Some permissions are missing. You can continue, but dictation will not fully work until they are allowed.
onboarding-model-intro = VoiceCraft uses Parakeet Ultra, which runs locally on this Mac. Your voice never leaves it.
onboarding-model-size = Download size: about 632 MB.
onboarding-try-intro = Click in the box below, press the shortcut and speak. Your words appear in the box.
onboarding-try-hint = Your dictation appears here.

## Recording pill
pill-recording = Listening
pill-transcribing = Transcribing…
pill-pasted = Pasted
pill-copied = Copied to the clipboard
pill-copied-no-accessibility = Copied — allow Accessibility to paste
pill-copied-app-changed = Copied — the app changed
pill-cancelled = Cancelled
pill-nothing-heard = Didn’t catch that — try a bit closer
pill-error-microphone = Microphone unavailable
pill-error-microphone-permission = Microphone access needed
pill-error-model-not-ready = The voice model is not ready yet
pill-error-transcription = Transcription failed
pill-error-generic = Something went wrong
pill-call-detected = Call detected
pill-call-detected-app = { $app } call detected
pill-call-record = Record
settings-detect-calls = Offer to record when a call starts
settings-identify-speakers = Tell voices apart
settings-identify-speakers-hint = Splits the voices into "Person 1", "Person 2"… that you can rename: those of calls, and those the microphone hears (lectures, people in the room). The voices are grouped once more at the end of the meeting. Runs on this Mac; a small voice model (15 MB) is downloaded the first time a meeting starts.
settings-detect-calls-hint = When a call app (Zoom, Teams, Meet in the browser…) uses the microphone, the pill offers to record. Nothing starts without your click.
pill-meeting = Meeting · { $time }
pill-meeting-hint = Opens the meeting window. Recording continues.
pill-meeting-paused = Meeting paused · { $time }
pill-meeting-paused-hint = Opens the meeting window, to resume it.
pill-paused-sleep = Meeting paused while the Mac slept
pill-paused-reminder = Meeting paused for { $hours } h
pill-resume = Resume

## Menu bar
menu-open = Open VoiceCraft
menu-start-dictation = Start dictation
menu-stop-dictation = Stop dictation
menu-start-meeting = Start a meeting
menu-open-meeting = Open the current meeting
menu-pause-meeting = Pause the meeting
menu-resume-meeting = Resume the meeting
menu-recent = Recent dictations (click to copy)
menu-quit = Quit VoiceCraft

## Meetings (services)
meeting-title-format = %Y-%m-%d at %H:%M
meeting-default-title = Meeting
meeting-speaker-me = Me
meeting-speaker-file = Recording
meeting-speaker-them = Them
meeting-speaker-person = Person { $number }
meeting-speakers-title = Speakers
meeting-speaker-rename = Rename
meeting-speaker-name-hint = Name
meeting-speaker-save = Save

## Prompt names
prompt-name-summary-default = Default summary
prompt-name-client-report = Client meeting report
prompt-name-team-standup = Team stand-up
prompt-name-interview = Interview
prompt-name-merge-default = Default merge
prompt-name-ask-default = Default answer

## Shared formats and AI errors
date-format = %Y-%m-%d
time-format = %H:%M
ai-error-offline = Cannot reach the AI provider — check Settings › AI and MCP.
ai-error-auth = API key refused: check it or save a new one.
ai-error-model-not-found = The AI provider does not know this model — check Settings › AI and MCP.
ai-error-rate-limited = The AI provider is limiting requests. Try again in a moment.
ai-error-other = The AI request failed. Try again.

## Language names
lang-name-fr = French
lang-name-en = English
lang-name-de = German
lang-name-es = Spanish
lang-name-it = Italian
lang-name-nl = Dutch
lang-name-pt = Portuguese

## Meetings list
meetings-file-choose = Choose an audio or video file to transcribe
meetings-file-running = Transcribing "{ $name }": { $percent }%
meetings-file-failed = Could not read "{ $name }". Try another format (mp3, m4a, wav, mp4, mov).
meetings-file-stop = Stop
meetings-ask-all = Ask all meetings
title-ask-all = All your *meetings*
meetings-ask-all-empty-body = Ask a question about all your meetings: the AI reads the ones most related to it and cites their title and date.
meetings-ask-all-clear-body = The questions and answers about all meetings will be deleted permanently. The meetings themselves are kept.
meetings-ask-all-hint = Ask a question about all your meetings…
title-files = Transcribe a *file*
files-intro = An audio or video recording becomes a meeting, transcribed on your Mac.
files-drop = Drop an audio or video file here
files-drop-or = or
files-model-needed = The voice model must be downloaded first (see Home).
files-choose = Choose a file
files-done = "{ $name }" is transcribed.
files-open = Open the meeting
files-formats-title = Compatible files
files-formats-audio-label = Audio
files-formats-audio = MP3, M4A, WAV, AIFF, CAF, AAC, FLAC
files-formats-video-label = Video
files-formats-video = MP4, MOV, M4V, 3GP (only the sound is used)
files-formats-length-label = Length
files-formats-length = No limit. Transcription runs much faster than the file's length; you can keep using your Mac.
files-formats-result-label = Result
files-formats-result = A new meeting, with summary and chat. Voices are not told apart: everything appears under "Recording".
meetings-start = Start a meeting
meetings-open = Open
meetings-open-live = Open
meetings-recording = Recording · { $time }
meetings-paused = Paused · { $time }
meetings-search-hint = Search meetings
meetings-empty = No meeting yet.
meetings-empty-search = No meeting matches this search.
meetings-count =
    { $count ->
        [one] { $count } meeting
       *[other] { $count } meetings
    }
meetings-selected =
    { $count ->
        [one] { $count } meeting selected
       *[other] { $count } meetings selected
    }
meetings-select-row = Select the meeting “{ $title }”
meetings-day-today = Today
meetings-day-yesterday = Yesterday
meetings-status-recording = Recording
meetings-status-transcribing = Transcribing
meetings-status-done = Done
meetings-status-failed = Failed
meetings-merged-marker = Merged
meetings-merge-parts =
    { $count ->
        [one] { $count } part
       *[other] { $count } parts
    }
meetings-delete-selected = Delete ({ $count })
meetings-merge-selected = Merge ({ $count })
meetings-folder-all = All
meetings-folder-new = Folder
meetings-folder-new-ellipsis = New folder…
meetings-folder-new-title = New folder
meetings-folder-rename = Rename folder
meetings-folder-rename-title = Rename the folder
meetings-folder-name-hint = Folder name (a subject, a client, a project…)
meetings-folder-create = Create
meetings-folder-delete = Delete folder
meetings-folder-delete-title = Delete the folder “{ $name }”?
meetings-folder-delete-body = The meetings in it are kept: they simply no longer have a folder.
meetings-folder-move = Move to… ({ $count })
meetings-folder-none = No folder
meetings-folder-label = Folder
meetings-folder-empty = No meetings in this folder. Select meetings in “All”, then “Move to…”.
meetings-live-excluded = The meeting being recorded is not included.
meetings-confirm-delete-title =
    { $count ->
        [one] Delete { $count } meeting?
       *[other] Delete { $count } meetings?
    }
meetings-confirm-delete-body = Their transcripts and summaries will be deleted permanently. This cannot be undone.

## Merge dialog
meetings-merge-title =
    { $count ->
        [one] Merge { $count } *meeting*
       *[other] Merge { $count } *meetings*
    }
meetings-merge-keeps-originals = The original meetings are kept.
meetings-merge-name = Title
meetings-merged-default-title = Merged meeting { $date }
meetings-merge-prompt = Prompt
meetings-merge-prompt-note = Prompts are edited in Settings › Prompts.
meetings-merge-confirm = Merge
meetings-merge-running = Merging…
meetings-merge-cancel-ai = Cancel the merge

## Meeting detail
meetings-back = Back
meetings-title-hint = Meeting title
meetings-not-found = This meeting no longer exists.
meetings-my-notes = My notes
meetings-notes-hint = Your own notes for this meeting
meetings-summary = Summary
meetings-summary-prompt = Summary prompt
meetings-summary-generate = Generate
meetings-summary-regenerate = Regenerate
meetings-summary-cancel = Cancel
meetings-summary-running = Writing the summary…
meetings-summary-none = No summary yet.
meetings-summary-after-end = The summary can be generated once the meeting is finished and transcribed.
meetings-transcript = Transcript
meetings-transcript-empty = No transcript yet.
meetings-export-md = Export as .md
meetings-export-pdf = Export as PDF
meetings-export-pdf-all = Export everything as PDF
meetings-export-pdf-title = Where should the PDF file be saved?
meetings-export-title = Where should the Markdown file be saved?
meetings-export-done = File saved.
meetings-export-failed = The file could not be saved.
meetings-copy-markdown = Copy as Markdown
meetings-copy-transcript = Copy transcript
meetings-chat = Chat
meetings-chat-hint = Ask a question about this meeting…
meetings-chat-send = Send
meetings-chat-stop = Stop
meetings-chat-clear = Clear conversation
meetings-chat-clear-title = Clear the conversation?
meetings-chat-clear-body = The questions and answers of this meeting will be deleted permanently. The transcript, summary and your notes are kept.
meetings-chat-copy = Copy
meetings-chat-thinking = Thinking…
meetings-chat-empty-title = Ask your questions
meetings-chat-empty-body = The AI answers only from the transcript, the summary and your notes. The conversation is kept with the meeting.
meetings-chat-suggest-decisions = What decisions were made?
meetings-chat-suggest-actions = Who has to do what, and by when?
meetings-chat-suggest-missed = What might I have missed?
meetings-summary-copy = Copy summary
meetings-notes-autosave = Your notes are saved automatically and sent to the AI along with the transcript.

## Live meeting
meetings-live-title = Recording
meetings-live-mic-on = Microphone: on
meetings-live-mic-off = Microphone: muted
meetings-live-system-on = System audio: on
meetings-live-system-off = System audio: off
meetings-live-pending =
    { $count ->
        [one] { $count } segment waiting to be transcribed
       *[other] { $count } segments waiting to be transcribed
    }
meetings-live-mute = Mute microphone
meetings-live-unmute = Unmute microphone
meetings-live-stop = Stop the meeting
meetings-live-pause = Pause
meetings-live-resume = Resume
meetings-live-paused = Paused
meetings-live-paused-note = Nothing is recorded and the microphone is free. You can close the computer: the meeting picks up where it stopped when you click “Resume”.
meetings-mark = ★ Mark this moment
meetings-mark-hint = Highlights what was just said (the last 30 seconds and the next 15) in the transcript and the summary. Shortcut: ⌃⌥M.
meetings-mark-row = ★ Important moment · { $time }
meetings-mark-remove = Remove
meetings-live-note = Closing windows does not stop the recording. Use “Stop the meeting” to end it.

## Floating meeting panel
panel-tab-transcript = Transcript
panel-tab-notes = Notes
panel-notes-hint = Saved automatically with the meeting, and given to the AI.
panel-tab-chat = Chat
panel-chat-empty = Ask a question about what has been said so far.
panel-title = VoiceCraft meeting
panel-open = Open in VoiceCraft
panel-all-meetings = All meetings

## Prompts
prompts-new = New prompt
prompts-new-name = New prompt
prompts-restore-default = Restore default prompt
prompts-restore-hint-builtin = Rewrites this prompt with the built-in text.
prompts-restore-hint-custom = Goes back to the default prompt. This custom prompt is not changed.
prompts-default-label = { $name } (default)
prompts-in-use-label = { $name } · in use
prompts-name = Name
prompts-body = Prompt text
prompts-empty = No prompt to show.
prompts-use-summaries = Use for summaries
prompts-use-merges = Use for merges
prompts-confirm-delete-title = Delete “{ $name }”?
prompts-confirm-delete-body = This prompt will be deleted permanently.

## Settings
settings-option-system = System
settings-language = Interface language
settings-ui-language-en = English
settings-ui-language-fr = Français
settings-ui-scale = Interface size
settings-ui-scale-hint = Also from the keyboard: ⌘ + to enlarge, ⌘ − to reduce, ⌘ 0 for the usual size.
settings-ui-scale-small = Small
settings-ui-scale-medium = Normal
settings-ui-scale-large = Large
settings-ui-scale-xl = Very large
settings-theme = Theme
settings-theme-light = Light
settings-theme-dark = Dark
settings-updates = Updates
settings-updates-auto-check = Check for updates automatically
settings-updates-auto-install = Download and install automatically
settings-updates-check-now = Check now
settings-updates-checking = Checking…
settings-updates-last-checked = Last checked: { $date }
settings-updates-never = never
settings-updates-installed = Installed version: { $version }
settings-updates-waiting = An update will install when the current recording ends.
settings-about = About
settings-licences = Third-party licences

settings-shortcut = Shortcut
settings-volume-value = { $percent }%
key-space = Space
settings-shortcut-change = Change
settings-shortcut-reset = Reset { $shortcut }
settings-shortcut-listening = Press your shortcut… (Esc to cancel)
settings-shortcut-saved = Shortcut saved
settings-shortcut-needs-modifier = Add ⌘, ⌥, ⌃ or fn: a single key would block typing.
settings-shortcut-reserved = This shortcut is already used by macOS.
settings-shortcut-no-accessibility = Allow accessibility to record a shortcut.
settings-shortcut-tip = Tip: a modifier key alone also works, for example right ⌥ (the default) or fn. Typing a character with it (like “{"{"}”) does not start a dictation.
key-side-right = right
key-return = Return
key-tab = Tab
key-delete = Delete
key-forward-delete = Fwd Delete
key-escape = Esc
key-home = Home
key-end = End
key-page-up = Page up
key-page-down = Page down
key-keypad-enter = Enter
key-unknown = Key { $code }
settings-mode = Mode
settings-mode-hold-or-tap = Hold or tap
settings-mode-hold-only = Hold, or double tap
settings-mode-toggle = Toggle
settings-mode-hold-or-tap-help = Hold the shortcut while you speak, or tap it once to start and again to stop.
settings-mode-hold-only-help = Hold the shortcut while you speak. To dictate without holding it, press it twice quickly; one press stops.
settings-mode-toggle-help = Tap the shortcut to start and tap again to stop.
settings-microphone = Microphone
settings-mic-default = System default
settings-mic-missing = Unavailable microphone
settings-sensitivity = Input sensitivity
settings-sensitivity-normal = Normal
settings-sensitivity-low = Low
settings-sensitivity-off = Off
settings-max-minutes = Maximum dictation length (minutes)
settings-sounds = Play sounds
settings-volume = Volume
settings-add-space = Add a space after pasting
settings-copy-only = Copy only (never paste)
settings-show-in-dock = Show in the Dock
settings-show-in-dock-hint = VoiceCraft also appears in the Dock and in ⌘ Tab; clicking its icon opens the window. Otherwise it stays in the menu bar only.
settings-diagnostic = Help
settings-diagnostic-help = Something not working? Copy the diagnostic and paste it in your message: it holds the version, the state of the app and technical messages. It holds no dictation, transcript, note, question, name or key.
settings-diagnostic-copy = Copy the diagnostic
settings-diagnostic-reveal = Show the log file
settings-my-voice = Recognise my voice
settings-my-voice-hint = VoiceCraft learns your voice from your dictations, to know which lines of a meeting are yours. Only a voice print (a list of numbers) is kept, on this Mac, never the audio.
settings-my-voice-known = Voice learnt
settings-my-voice-learning = Not learnt yet: dictate a few times
settings-my-voice-forget = Forget my voice
settings-open-panel = Open the floating panel when a meeting starts
settings-open-panel-hint = When off, only the pill shows: click it to open the panel.
auto-summary-question = Writing summaries by itself would send the text of every meeting (transcript, notes, names) to { $service }, an online service, as soon as it ends. Until you agree, no summary is sent by itself.
auto-summary-allow = Allow
auto-summary-allow-now = Allow and summarize
auto-summary-refuse = No, only when I ask
auto-summary-allowed = Automatic sending to { $service } is allowed. Turn the option off to take your agreement back.
settings-auto-summary = Summary at the end of a meeting
settings-auto-summary-hint = When a meeting or a transcribed file is finished, the summary is written by itself with the AI provider chosen above.
settings-light-cleanup = Light clean-up
settings-light-cleanup-hint = Removes hesitations (“um”, “uh”) and words said twice by mistake, in English and French.
settings-voice-commands = Voice commands (English)
settings-dictation-languages = Dictation languages
settings-dictation-languages-help = At least one language is required.
settings-engine = Speech engine
settings-engine-parakeet = Parakeet Ultra — primary engine
settings-engine-permanent = Parakeet Ultra is the permanent speech engine of VoiceCraft. It cannot be removed, disabled or replaced.
settings-engine-whisper = Whisper Large v3 Turbo
settings-engine-apple-speech = Apple Speech
settings-engine-later = { $name }: available in a later version

settings-system-audio = Capture system audio during meetings
settings-summary-language = Summary language
settings-summary-language-same = Same as the meeting
settings-provider = AI provider
settings-provider-ollama = Ollama (local)
settings-provider-openai = Other
settings-base-url = Base URL
settings-model = Model
settings-model-hint = Model name
settings-api-key = API key
settings-api-key-save = Save key
settings-api-key-remove = Remove key
settings-api-key-present = Key saved
settings-api-key-where = Get a key at { $site }.
settings-provider-anthropic = Claude
settings-provider-anthropic-desc = Anthropic models. All you need is your API key.
settings-provider-chatgpt = ChatGPT
settings-provider-chatgpt-desc = OpenAI models. All you need is your API key.
settings-provider-mistral = Mistral
settings-provider-mistral-desc = Mistral AI models, hosted in Europe. All you need is your API key.
settings-provider-ollama-desc = Models running on this Mac with Ollama. Nothing leaves your computer.
settings-provider-openai-desc = Any service that speaks the OpenAI protocol: give its address, a model and a key.
settings-model-other = Other model…
settings-model-main = Main model
settings-task-models = Model for each task
settings-task-models-hint = Each task uses the main model unless you choose another one. For example, a fast model for dictations and a more powerful one for summaries.
settings-task-model-dictation = Tidying up dictations
settings-task-model-summary = Meeting summaries and merges
settings-task-model-chat = Questions about meetings
settings-task-model-main = Main model
settings-task-model-main-named = Main model ({ $model })
settings-ai-dictation = Tidying up dictations
settings-ai-summaries = Meeting summaries
settings-ai-mcp = AI apps access (MCP)
settings-share-vocabulary = Give my vocabulary to the AI
settings-share-vocabulary-hint = The words of the Vocabulary tab are sent with the transcript, so the AI spells names and technical terms right in summaries, merges and answers.
settings-ai-cleanup-moved = Tidying up dictations with AI is set in the "AI and MCP" tab.
settings-models-loading = Loading models…
settings-models-refresh = Refresh
settings-test = Test
settings-test-running = Testing…
settings-test-ok = The provider answers correctly.
settings-provider-note = The default summary prompt and the language rule apply to every provider.

settings-prompts-summary = Summary prompts
settings-prompts-merge = Merge prompts
settings-prompts-ask = Chat
settings-prompts-ask-note = Instructions given to the AI when you ask a question in a meeting's Chat tab.
settings-chat-instructions = AI instructions
settings-chat-suggestions = Suggested questions
settings-chat-suggestions-note = Shown in a meeting's Chat tab while the conversation is empty: one click asks the question. Six at most.
settings-chat-suggestion-hint = For example: Which figures were mentioned?
settings-chat-suggestion-remove = Remove
settings-chat-suggestion-add = Add a question
settings-chat-suggestions-restore = Restore the default questions

settings-history-enabled = Keep a history of dictations
settings-retention = Keep history
settings-retention-forever = Forever
settings-retention-last-100 = Last 100
settings-retention-3-days = 3 days
settings-retention-2-weeks = 2 weeks
settings-retention-3-months = 3 months

permission-system-audio-name = System audio recording
permission-system-audio-why = Needed to transcribe the other participants of a call. Without it, only your microphone is recorded (macOS only provides silence).
panel-system-audio-missing = Only your microphone is recorded: allow system audio to transcribe the other participants.
panel-system-audio-allow = Allow

## Accessibility entry left from an older build
permission-accessibility-stale-help = Already switched on in System Settings? macOS may be keeping an entry from an older copy of VoiceCraft. In that list, select VoiceCraft, remove it with “−”, then relaunch VoiceCraft and allow it again.
permission-relaunch = Relaunch VoiceCraft

panel-transcript-waiting = The transcript appears here as the meeting goes on, a few seconds after each pause.

prompt-name-lecture = Lecture notes

pill-resting-hint = Hold { $shortcut } to dictate

# Page titles: the part between asterisks is set in italics.
title-home = Hello, *shall we dictate?*
title-meetings = Your *meetings*
title-history = Your *history*
title-vocabulary = Your *vocabulary*
title-settings = Your *settings*
title-onboarding-permissions = A few *permissions*
title-onboarding-model = The *speech model*
title-onboarding-try = Your turn to *speak*

home-hero = Hold { $shortcut } and *speak.*
home-hero-sub = Your voice stays on this Mac: everything is transcribed locally.
home-week = This week
home-stat-words = words dictated
home-stat-dictations = dictations
home-stat-saved = minutes saved
home-totals = All time: { $words } words dictated · { $meetings } { $meetings ->
    [one] meeting
   *[other] meetings
}

model-tag-ready = Ready
model-tag-missing = To download
model-tag-downloading = Downloading…
model-tag-loading = Loading…
model-tag-failed = Error
model-tag-unknown = Checking…

settings-show-pill = Show the resting pill
settings-show-pill-hint = A small bar at the bottom of the screen: hover it to see the shortcut, click it to dictate.
settings-pill-position = Pill position
settings-pill-position-left = Bottom left
settings-pill-position-center = Bottom centre
settings-pill-position-right = Bottom right
selection-count = { $count } selected
selection-clear-all = Deselect all
ai-error-billing = The provider account has no credit or billing is not enabled.
ai-error-refused = The model refused the request.
ai-error-no-key = No API key is saved for this provider: add it in Settings › AI and MCP.
ai-error-busy = Another AI request was running.
panel-stop = Stop
nav-stats = Statistics
title-stats = Your *statistics*
stats-period-7d = 7 days
stats-period-30d = 30 days
stats-period-12m = 12 months
stats-period-all = All time
stats-words = words dictated
stats-dictations = dictations
stats-saved = minutes saved
stats-wpm = words per minute
stats-meetings = meetings recorded
stats-meetings-time = in meetings
stats-duration-hm = { $hours } h { $minutes } min
stats-duration-m = { $minutes } min
stats-chart-days = Words dictated per day
stats-chart-months = Words dictated per month
stats-chart-hover = { $label }: { $words } { $words ->
    [one] word
   *[other] words
}
stats-day-format = %d/%m
stats-month-format = %m/%y
stats-apps = Most used apps
stats-apps-count = { $count } { $count ->
    [one] dictation
   *[other] dictations
}
stats-languages = Languages used
stats-empty = Nothing to show yet
stats-empty-body = Dictate a few sentences and your statistics appear here.
stats-app-other = Other

# Meeting audio (recordings kept on this Mac)
size-kb = { $n } KB
size-mb = { $n } MB
size-gb = { $n } GB
decimal-point = .
meetings-audio-tag = Audio
meetings-audio-label = Recording
meetings-audio-in-progress = Recording in progress
meetings-audio-listen = Listen
player-play = Play
player-pause = Pause
player-seek = Playback position
player-close = Close the player
meetings-audio-reveal = Show in Finder
meetings-audio-export = Export…
meetings-audio-export-title = Export the recording
meetings-audio-delete = Delete the audio
meetings-audio-delete-title = Delete this recording?
meetings-audio-delete-body = The audio file is deleted from this Mac. The transcript and the summary are kept.
meetings-retranscribe = Transcribe again
meetings-retranscribe-hint = Transcribes the recording again with the current speech model and settings.
meetings-retranscribe-title = Transcribe this meeting again?
meetings-retranscribe-body = The recording is transcribed again with the current speech model, vocabulary and settings, and the speakers are worked out again. The new lines replace the current ones: your corrections and the names given to speakers are lost. The summary, notes and chat stay.
meetings-retranscribe-confirm = Transcribe again
meetings-retranscribing = Transcribing the recording again… { $percent } %
meetings-recovering = Finishing this meeting, which was interrupted (the app or the Mac stopped)… { $percent } %
meetings-retranscribe-failed = The recording could not be transcribed again; the lines were kept as they were.
meetings-line-listen = Listen from here
meetings-line-edit = Correct this line
meetings-line-who = Said by
meetings-line-save = Save
meetings-line-empty = A line cannot be empty.
meetings-vocab-offer = Add “{ $heard }” → “{ $meant }” to the vocabulary? Your next dictations and meetings will write it this way.
meetings-vocab-offer-add = Add to the vocabulary
meetings-vocab-offer-no = No thanks
meetings-vocab-offer-done = Added to the vocabulary.
meetings-vocab-offer-exists = This phrase is already in the vocabulary.
settings-audio = Meeting audio
settings-audio-keep = Keep the audio of meetings
settings-audio-keep-hint = The recordings stay on this Mac, in the VoiceCraft folder. They are never sent anywhere, not even to the AI.
settings-audio-retention = Keep recordings
settings-audio-retention-hint = Older recordings are deleted automatically; the transcripts stay.
settings-audio-retention-forever = Forever
settings-audio-retention-days =
    { $count ->
        [one] { $count } day
       *[other] { $count } days
    }
settings-audio-empty = No meeting audio on this Mac.
settings-audio-summary =
    { $count ->
        [one] { $count } recording · { $size }
       *[other] { $count } recordings · { $size }
    }
settings-audio-more =
    { $count ->
        [one] And { $count } older recording.
       *[other] And { $count } older recordings.
    }
settings-audio-row-delete = Delete
settings-audio-open-folder = Open the folder
settings-audio-delete-all = Delete all meeting audio
settings-audio-confirm-all-title =
    { $count ->
        [one] Delete { $count } recording?
       *[other] Delete { $count } recordings?
    }
settings-audio-confirm-all-body = { $size } will be freed on this Mac. The transcripts and the summaries of the meetings are kept. This cannot be undone.
settings-folder-audio = Meeting audio
settings-folder-audio-hint = The recordings of your meetings (one folder per meeting).
notes-tool-title = Title
notes-tool-bold = Bold
notes-tool-italic = Italic
notes-tool-strike = Strikethrough
notes-tool-bullets = Bullet list
notes-tool-numbers = Numbered list
notes-tool-tasks = Check list
notes-tool-quote = Quote
notes-tool-rule = Separator

## Meeting alerts (pill: short; main window: full sentence)
pill-alert-model-not-ready = Voice model not ready: meeting not started
pill-alert-mic-lost = Microphone cut · reconnecting…
pill-alert-mic-back = Microphone back
pill-alert-audio-not-saved = Sound no longer recorded
pill-alert-parts-missed =
    { $count ->
        [one] { $count } passage not transcribed
       *[other] { $count } passages not transcribed
    }
meeting-alert-model-not-ready = The meeting did not start: the voice model is not ready. Finish its download in Settings › Transcription, then try again.
pill-alert-summary-failed = The summary could not be written
meeting-alert-summary-failed = The summary could not be written. Open the meeting to see why and try again.
pill-alert-marked = Moment marked ★
meeting-alert-marked = Moment marked as important.
meetings-summary-failed = The summary could not be written.
meetings-summary-retry = Try again
meeting-alert-mic-lost = The microphone stopped during the meeting. VoiceCraft is looking for it and resumes on its own; what was said before is kept.
meeting-alert-mic-back = The microphone works again: the meeting goes on.
meeting-alert-audio-not-saved = The meeting's sound can no longer be kept (disk full?). The transcript goes on.
meeting-alert-parts-missed =
    { $count ->
        [one] One passage of the meeting could not be transcribed. If the recording is kept, "Retranscribe" can recover it.
       *[other] { $count } passages of the meeting could not be transcribed. If the recording is kept, "Retranscribe" can recover them.
    }
panel-mic-lost = The microphone stopped: reconnecting. Check that it is plugged in.
quit-confirm-title = A meeting is recording
quit-confirm-body = VoiceCraft stops the meeting, keeps what was recorded and finishes the transcript before quitting.
quit-confirm-yes = Stop and quit
