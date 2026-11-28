//! Call detection: when another app keeps the microphone busy while a call app (or a browser)
//! is running, the pill offers to record the meeting. Polls every few seconds while idle.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cv_domain::app::DictationPhase;
use cv_platform_macos::audio_activity;

use super::Services;

const POLL: Duration = Duration::from_secs(3);
/// The microphone must be busy this many polls in a row (filters short uses).
const CONFIRM_POLLS: u32 = 2;
/// The offer disappears by itself after this long.
const OFFER_FOR: Duration = Duration::from_secs(45);

/// Shared "Not now" flag: set by the command, read by the polling thread.
#[derive(Debug, Clone, Default)]
pub struct CallDetector {
    dismissed: Arc<AtomicBool>,
}

impl CallDetector {
    pub fn dismiss(&self, sv: &Services) {
        self.dismissed.store(true, Ordering::SeqCst);
        sv.set_state(|s| s.call_suggestion = None);
    }

    pub fn spawn(&self, sv: Services) {
        let dismissed = self.dismissed.clone();
        let _ = thread::Builder::new()
            .name("cv-calls".into())
            .spawn(move || run(&sv, &dismissed));
    }
}

fn run(sv: &Services, dismissed: &AtomicBool) {
    let mut busy_polls = 0_u32;
    let mut offered_at: Option<Instant> = None;
    loop {
        thread::sleep(POLL);
        let state = sv.state.get();
        let idle = state.meeting.is_none()
            && matches!(state.dictation, DictationPhase::Idle)
            && sv.settings().meetings.detect_calls;
        // Our own recordings also make the microphone busy: only look while idle.
        let in_call = idle && audio_activity::input_in_use_by_others();
        if !in_call {
            busy_polls = 0;
            // The call ended (or we are recording): a later call may be offered again.
            if idle || state.meeting.is_some() {
                dismissed.store(false, Ordering::SeqCst);
            }
            offered_at = None;
            if state.call_suggestion.is_some() {
                sv.set_state(|s| s.call_suggestion = None);
            }
            continue;
        }
        busy_polls = busy_polls.saturating_add(1);
        if dismissed.load(Ordering::SeqCst) || busy_polls < CONFIRM_POLLS {
            continue;
        }
        match offered_at {
            Some(at) if at.elapsed() >= OFFER_FOR => {
                dismissed.store(true, Ordering::SeqCst);
                sv.set_state(|s| s.call_suggestion = None);
            }
            Some(_) => {}
            None => {
                if let Some(app) = audio_activity::running_call_app() {
                    offered_at = Some(Instant::now());
                    let name = app.display_name().to_owned();
                    sv.set_state(|s| s.call_suggestion = Some(name));
                }
            }
        }
    }
}
