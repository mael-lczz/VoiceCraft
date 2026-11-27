//! Dictation session state (pure). The caller performs the side effects.

use crate::hotkey::Action;

/// Clips shorter than this are ignored.
pub const MIN_CLIP_MS: u64 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationState {
    Idle,
    Recording { started_ms: u64 },
    Transcribing,
    Pasting,
}

/// What the caller must do after an [`Action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    /// Start capturing audio.
    StartRecording,
    /// Stop capturing and transcribe; hand the ticket back with the result.
    Transcribe { ticket: u64 },
    /// Clip shorter than [`MIN_CLIP_MS`]: drop the audio, nothing to do.
    TooShort,
    /// Recording cancelled: drop the audio.
    RecordingCancelled,
    /// Transcription cancelled: its result will be discarded.
    TranscriptionCancelled,
    /// The action does not apply in the current state.
    Ignored,
}

/// Result of the transcription engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineOutput {
    pub text: String,
    pub speech_detected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No speech or empty text: nothing to paste.
    Empty,
    /// Text ready to post-process and paste (state is now `Pasting`).
    Text(String),
    /// The session was cancelled or superseded: drop the result.
    Discarded,
}

#[derive(Clone, Debug)]
pub struct SessionMachine {
    state: DictationState,
    max_duration_ms: u64,
    generation: u64,
}

impl SessionMachine {
    /// `max_duration_secs == 0` means no limit.
    #[must_use]
    pub fn new(max_duration_secs: u32) -> Self {
        Self {
            state: DictationState::Idle,
            max_duration_ms: u64::from(max_duration_secs) * 1000,
            generation: 0,
        }
    }

    pub fn set_max_duration_secs(&mut self, secs: u32) {
        self.max_duration_ms = u64::from(secs) * 1000;
    }

    #[must_use]
    pub fn state(&self) -> DictationState {
        self.state
    }

    /// Returns `Some(Action::Stop)` when the maximum duration is reached.
    #[must_use]
    pub fn tick(&self, now_ms: u64) -> Option<Action> {
        match self.state {
            DictationState::Recording { started_ms }
                if self.max_duration_ms > 0
                    && now_ms.saturating_sub(started_ms) >= self.max_duration_ms =>
            {
                Some(Action::Stop)
            }
            _ => None,
        }
    }

    pub fn apply(&mut self, action: Action, now_ms: u64) -> Transition {
        match (action, self.state) {
            (Action::Start, DictationState::Idle) => {
                self.generation += 1;
                self.state = DictationState::Recording { started_ms: now_ms };
                Transition::StartRecording
            }
            (Action::Stop, DictationState::Recording { started_ms }) => {
                if now_ms.saturating_sub(started_ms) < MIN_CLIP_MS {
                    self.state = DictationState::Idle;
                    Transition::TooShort
                } else {
                    self.state = DictationState::Transcribing;
                    Transition::Transcribe {
                        ticket: self.generation,
                    }
                }
            }
            (Action::Cancel, DictationState::Recording { .. }) => {
                self.state = DictationState::Idle;
                Transition::RecordingCancelled
            }
            (Action::Cancel, DictationState::Transcribing) => {
                self.generation += 1;
                self.state = DictationState::Idle;
                Transition::TranscriptionCancelled
            }
            _ => Transition::Ignored,
        }
    }

    /// Feeds the engine result for `ticket`.
    pub fn finish_transcription(&mut self, ticket: u64, output: &EngineOutput) -> Outcome {
        if ticket != self.generation || self.state != DictationState::Transcribing {
            return Outcome::Discarded;
        }
        let text = output.text.trim();
        if !output.speech_detected || text.is_empty() {
            self.state = DictationState::Idle;
            return Outcome::Empty;
        }
        self.state = DictationState::Pasting;
        Outcome::Text(text.to_owned())
    }

    /// The engine failed for `ticket`: back to idle (ignored if stale).
    pub fn fail_transcription(&mut self, ticket: u64) {
        if ticket == self.generation && self.state == DictationState::Transcribing {
            self.state = DictationState::Idle;
        }
    }

    /// Pasting (or copying) is done.
    pub fn finish_paste(&mut self) {
        if self.state == DictationState::Pasting {
            self.state = DictationState::Idle;
        }
    }

    /// Hard reset after an error; invalidates any pending result.
    pub fn abort(&mut self) {
        self.generation += 1;
        self.state = DictationState::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(text: &str, speech: bool) -> EngineOutput {
        EngineOutput {
            text: text.to_owned(),
            speech_detected: speech,
        }
    }

    fn transcribing() -> (SessionMachine, u64) {
        let mut m = SessionMachine::new(600);
        m.apply(Action::Start, 1000);
        match m.apply(Action::Stop, 3000) {
            Transition::Transcribe { ticket } => (m, ticket),
            other => unreachable!("unexpected {other:?}"),
        }
    }

    #[test]
    fn full_cycle() {
        let mut m = SessionMachine::new(600);
        assert_eq!(m.apply(Action::Start, 1000), Transition::StartRecording);
        assert_eq!(m.state(), DictationState::Recording { started_ms: 1000 });
        let Transition::Transcribe { ticket } = m.apply(Action::Stop, 2000) else {
            unreachable!("expected transcribe");
        };
        assert_eq!(m.state(), DictationState::Transcribing);
        assert_eq!(
            m.finish_transcription(ticket, &out("  hello ", true)),
            Outcome::Text("hello".to_owned())
        );
        assert_eq!(m.state(), DictationState::Pasting);
        m.finish_paste();
        assert_eq!(m.state(), DictationState::Idle);
    }

    #[test]
    fn too_short_clip_is_ignored() {
        let mut m = SessionMachine::new(600);
        m.apply(Action::Start, 1000);
        assert_eq!(m.apply(Action::Stop, 1299), Transition::TooShort);
        assert_eq!(m.state(), DictationState::Idle);
        m.apply(Action::Start, 2000);
        assert!(matches!(
            m.apply(Action::Stop, 2300),
            Transition::Transcribe { .. }
        ));
    }

    #[test]
    fn no_speech_or_blank_text_is_empty() {
        let (mut m, t) = transcribing();
        assert_eq!(
            m.finish_transcription(t, &out("hello", false)),
            Outcome::Empty
        );
        assert_eq!(m.state(), DictationState::Idle);
        let (mut m, t) = transcribing();
        assert_eq!(m.finish_transcription(t, &out("   ", true)), Outcome::Empty);
        assert_eq!(m.state(), DictationState::Idle);
    }

    #[test]
    fn max_duration_tick() {
        let mut m = SessionMachine::new(10);
        assert_eq!(m.tick(0), None);
        m.apply(Action::Start, 5000);
        assert_eq!(m.tick(14_999), None);
        assert_eq!(m.tick(15_000), Some(Action::Stop));
        assert!(matches!(
            m.apply(Action::Stop, 15_000),
            Transition::Transcribe { .. }
        ));
        assert_eq!(m.tick(99_999), None);
    }

    #[test]
    fn zero_max_duration_means_unlimited() {
        let mut m = SessionMachine::new(0);
        m.apply(Action::Start, 0);
        assert_eq!(m.tick(u64::MAX), None);
        m.set_max_duration_secs(1);
        assert_eq!(m.tick(1000), Some(Action::Stop));
    }

    #[test]
    fn cancel_during_recording() {
        let mut m = SessionMachine::new(600);
        m.apply(Action::Start, 0);
        assert_eq!(
            m.apply(Action::Cancel, 5000),
            Transition::RecordingCancelled
        );
        assert_eq!(m.state(), DictationState::Idle);
    }

    #[test]
    fn cancel_during_transcribing_discards_result() {
        let (mut m, t) = transcribing();
        assert_eq!(
            m.apply(Action::Cancel, 4000),
            Transition::TranscriptionCancelled
        );
        assert_eq!(m.state(), DictationState::Idle);
        assert_eq!(
            m.finish_transcription(t, &out("late", true)),
            Outcome::Discarded
        );
        assert_eq!(m.state(), DictationState::Idle);
    }

    #[test]
    fn stale_result_does_not_disturb_a_new_session() {
        let (mut m, t) = transcribing();
        m.apply(Action::Cancel, 4000);
        m.apply(Action::Start, 5000);
        assert_eq!(
            m.finish_transcription(t, &out("late", true)),
            Outcome::Discarded
        );
        assert_eq!(m.state(), DictationState::Recording { started_ms: 5000 });
        m.fail_transcription(t);
        assert_eq!(m.state(), DictationState::Recording { started_ms: 5000 });
    }

    #[test]
    fn invalid_actions_are_ignored() {
        let mut m = SessionMachine::new(600);
        assert_eq!(m.apply(Action::Stop, 0), Transition::Ignored);
        assert_eq!(m.apply(Action::Cancel, 0), Transition::Ignored);
        m.apply(Action::Start, 0);
        assert_eq!(m.apply(Action::Start, 10), Transition::Ignored);
        let (mut m, t) = transcribing();
        assert_eq!(m.apply(Action::Start, 9000), Transition::Ignored);
        assert!(matches!(
            m.finish_transcription(t, &out("x", true)),
            Outcome::Text(_)
        ));
        assert_eq!(m.apply(Action::Cancel, 9000), Transition::Ignored);
        assert_eq!(m.state(), DictationState::Pasting);
    }

    #[test]
    fn fail_and_abort_return_to_idle() {
        let (mut m, t) = transcribing();
        m.fail_transcription(t);
        assert_eq!(m.state(), DictationState::Idle);
        let (mut m, t) = transcribing();
        m.abort();
        assert_eq!(m.state(), DictationState::Idle);
        assert_eq!(
            m.finish_transcription(t, &out("x", true)),
            Outcome::Discarded
        );
    }
}
