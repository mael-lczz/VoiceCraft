# Recording pill — research notes

Research on the open-source MacParakeet app's floating dictation pill, for inspiration only. Behaviour and parameters are described in my own words; no code was copied.

## 1. Repository and licence

- Repository: https://github.com/moona3k/macparakeet (about 796 stars, not archived)
- Licence: the LICENSE file is GNU GPL v3. GitHub's API reports the SPDX field as NOASSERTION, so the field is not auto-detected, but the text is GPL-3.0.
- Last activity: last push 2026-11-22, last repo update 2026-11-25.
- Licence note for an original app: GPL-3.0 is copyleft. Reading the design and re-implementing the ideas in your own code is fine. Copying or adapting its source would oblige you to publish under GPL-3.0.

## 2. Relevant source files

Under `Sources/MacParakeet/Views/Dictation/`:
- `DictationOverlayController.swift`: the floating NSPanel and its placement.
- `DictationOverlayView.swift`: the SwiftUI pill with all states (ready, recording, cancelled, processing, formatting, success, no-speech, error).
- `WaveformView.swift`: the bar waveform.
- `IdlePillController.swift` and `IdlePillView.swift`: the small idle pill that sits when dictation is not active.
- `FormatterVisualView.swift`, `LoadingCaptionView.swift`: processing visuals and captions.

Elsewhere:
- `Sources/MacParakeetCore/Audio/AudioRecorder.swift`: computes the 0 to 1 audio level.
- `Sources/MacParakeet/Views/Components/DictationSoundController.swift` and `DictationSoundLibrary.swift`: dictation sounds.
- `Sources/MacParakeet/Views/Dictation/` also holds the view model (`DictationOverlayViewModel`), which the fetch did not reach. It is probably in the truncated part of the tree or in another folder.

## 3. Visual description

Overlay (recording pill)
- Shape: a capsule (fully rounded ends). Width is driven by content; the panel itself is 300 pt wide and 160 pt tall initially, and SwiftUI sizes the content inside it.
- Padding: horizontal 7 pt in most states, 10 pt for icon-only, 16 pt for hold-to-talk and command modes. Vertical 7 pt (10 pt icon-only, 5 pt for the expanded no-speech state).
- Background: a solid fill from a design-system token (`pillBackground`). No blur, no material.
- Border: a 1 pt inside stroke in `pillBorder`.
- Shadow: black at 30% opacity, blur radius 8 pt, downward offset 4 pt. The panel has its own system shadow turned off, because it drew an outline; SwiftUI draws the shadow instead.
- Position: on `NSScreen.main`, in the usable area below the status bar or top safe-area inset. The user can choose top or bottom anchoring (`DictationOverlayPlacement`). Exact margins are in a layout file not included in the fetch.
- Panel: non-activating, borderless, floating window level, joins all Spaces and works over full-screen apps. It is not key-activating but can still receive button clicks.

Idle pill (when not dictating)
- Capsule 48 x 10 pt.
- Fill: dark grey (white 25%) at 90% opacity.
- Border: 0.5 pt stroke at 40% opacity. Shadow: black 30%, radius 4 pt, offset 4 pt.
- No idle animation; nothing moves.
- On hover: springs to 148 x 30 pt (response 0.35 s, damping 0.8), fill switches to the pill background colour, border rises to 67% opacity, shadow radius grows to 8 pt, and 12 small white dots (3 pt, 4 pt gap, 25% opacity) fade in.
- Hover tooltip: appears 6 pt above (or below) the pill, fades and scales from 90% to 100% over 0.2 s, text 14 pt medium, shortcut names in a mauve colour.

## 4. States

- Idle / hidden: the small idle pill above. The recording pill is hidden (`orderOut`, no transition).
- Ready: a breathing ring (18 pt) inside a roughly 32 pt capsule. A brief pause while the gesture is evaluated. The ring's period and scale range are not in the fetched code.
- Recording (dictation): red dot, elapsed time in 12 pt monospaced text (ticks once per second), the waveform at 64 pt wide, a cancel "x" button and a stop square. Hold-to-talk shows only the dot, timer and waveform. Command mode shows a text card with the prompt.
- Recording with silence: there is no dedicated animation for silence while recording. At level 0 every waveform bar sits at its 4 pt floor, so the waveform is flat. Nothing breathes or pulses. The "no audio" feedback comes from the no-speech state below, which happens after recording ends with nothing detected.
- Cancelled: a countdown ring (24 pt, 1.5 pt stroke) that ticks once per second over a 5 s undo window, with an "Undo" capsule. Fades in over 200 ms.
- Processing: a 46 pt circular spinner (`SpinnerRingView`), with a short caption such as "Still transcribing..." (clears after 1.1 s). The spinner's rotation period is not in the fetched code. Fades in over 200 ms.
- Formatting: a "Seed of Life" visual for dictation or a spinner with "Refining..." for commands. Fades in over 250 ms.
- Success: a 26 pt green check. The ring draws over 350 ms (ease-out), the tick draws over 250 ms (ease-out) after a 250 ms delay. Scale from 0.8 with a spring (response 0.35 s, damping 0.7) plus fade.
- No speech ("more audio please"): the pill starts as a 46 pt circle with a 26 pt Merkaba icon dissolving. After 0.4 s it expands over 0.45 s (ease-out) into an oval with a leaf icon (14 pt, accent colour, opacity rising to 0.7 then receding to 0.3, rotating -18 to 18 degrees, drifting -4 to 6 pt vertically). The label fades in after a 0.15 s delay. A white light band (peak 16% opacity, blended with plus-lighter) sweeps across the pill. The comments say the sweep ends about 2.1 s after expansion, with dismissal around 2.5 s. The exact timing constants are in a file not fetched.
- Error: a 260 pt wide card with warning icon, title and subtitle, and a "Dismiss" button. Titles include Permission Required, Microphone Unavailable, Speech Engine Not Ready, No Speech Detected, Transcription Timed Out, Out of Memory and a generic fallback.
- Transitions: pill state changes animate over 250 ms ease-in-out. Live transcript readout: 10 pt corner radius, height change 180 ms, size change 200 ms, slide-and-fade 160 ms.
- Auto-dismiss: no timers for success, no-speech or error states are in the overlay files; the caller drives those transitions.

## 5. How the audio level drives the bars

- The level is computed in `AudioRecorder`: root-mean-square of each mono Float32 buffer, multiplied by 5 and clamped to 1. Linear, no dB conversion. The comment notes speech sits at about 0.0 to 0.3 at the mic.
- Smoothing: one-pole filter per buffer, previous value weighted 0.3 and new value 0.7. There are no separate attack and release constants, so the rise and fall speed depend on how often buffers arrive.
- The value is updated once per input buffer (no timer). Buffer size is not in the fetched code, and the UI's polling rate was not found.
- Waveform mapping: the bar height is 4 pt + 16 pt x min(1, level x 3) x a taper factor. The bars are not smoothed inside the view, so they jump with each update. The taper is 1 at the centre and 0.4 at the outermost bars, which gives a peaked shape.
- Decay: no explicit decay. When the level drops, bars snap down on the next update.

## 6. Sounds and haptics

- Sounds: a `DictationSoundController` plays cues. Each cue can be a custom imported file, a bundled preset `.wav`, or a macOS system sound (with a fallback to the system sound if the file fails). A silent style is supported. Which event plays which cue, asset names and default volumes are in files not fetched.
- Haptics: none found in the dictation code (no haptic manager calls).

## Gaps (not found or not readable in the fetch)

- Exact idle/ready breathing-ring period and scale; spinner rotation period and stroke width (`SpinnerRingView`, `BreathingRingView`, `MerkabaDissipateView` are in files not fetched).
- Timing constants for the no-speech sequence (`NoSpeechAnimationTiming`) and the design tokens (`DesignSystem.Colors.pillBackground` etc.).
- Overlay margins from screen edges (`DictationOverlayLayout`).
- Buffer size and UI polling rate for the audio level, and where the view model's `audioLevel` is written.
- Event-to-sound mapping and default volumes.
- The waveform's silence appearance was only confirmed from code (flat at floor), not from a screenshot or running the app.
