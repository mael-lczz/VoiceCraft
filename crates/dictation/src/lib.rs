//! cv-dictation: pure dictation logic (hotkey state machine, text post-processing,
//! paste decision, session state). No platform calls: everything is unit-testable.
#![forbid(unsafe_code)]

pub mod hotkey;
pub mod numbers;
pub mod paste;
pub mod session;
pub mod text;

pub mod recorder;
pub use hotkey::{Action, Decision, HotkeyMachine};
pub use paste::{PasteContext, PasteDecision, Reason};
pub use recorder::{RecorderOutcome, ShortcutRecorder};
pub use session::{DictationState, EngineOutput, Outcome, SessionMachine, Transition};
pub use text::{PostOptions, postprocess, with_trailing_space};
