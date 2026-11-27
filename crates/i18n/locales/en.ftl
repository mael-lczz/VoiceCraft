app-name = CraftVoice
app-tagline = Local dictation and meeting notes.

nav-home = Home
nav-meetings = Meetings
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
settings-tab-meetings = Meetings
settings-tab-prompts = Prompts
settings-tab-history = History
settings-tab-permissions = Permissions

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
history-select-all = Select all
history-clear-selection = Clear selection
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

onboarding-title = Set up CraftVoice
onboarding-step-of = Step { $current } of { $total }
onboarding-step-permissions = Permissions
onboarding-step-model = Speech model
onboarding-step-try = Try it
onboarding-back = Back
onboarding-next = Next
onboarding-finish = Finish
onboarding-mic-why = Needed to record your voice.
onboarding-accessibility-why = Needed to paste the text into the app you are using.
onboarding-permissions-warning = Some permissions are missing. You can continue, but dictation will not fully work until they are allowed.
onboarding-model-intro = CraftVoice uses Parakeet Ultra, which runs locally on this Mac. Your voice never leaves it.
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
pill-nothing-heard = Nothing heard
pill-error-microphone = Microphone unavailable
pill-error-microphone-permission = Microphone access needed
pill-error-model-not-ready = The voice model is not ready yet
pill-error-transcription = Transcription failed
pill-error-generic = Something went wrong
pill-meeting = Meeting · { $time }
pill-meeting-hint = Opens the meeting window. Recording continues.

## Menu bar
menu-open = Open CraftVoice
menu-start-dictation = Start dictation
menu-stop-dictation = Stop dictation
menu-start-meeting = Start a meeting
menu-open-meeting = Open the current meeting
menu-quit = Quit CraftVoice

## Meetings (services)
meeting-default-title = Meeting
meeting-speaker-me = Me
meeting-speaker-them = Them

## Prompt names
prompt-name-summary-default = Default summary
prompt-name-client-report = Client meeting report
prompt-name-team-standup = Team stand-up
prompt-name-interview = Interview
prompt-name-merge-default = Default merge
prompt-name-ask-default = Default answer
