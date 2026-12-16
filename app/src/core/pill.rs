//! Drives the recording pill from the live state, and routes pill clicks.

use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded};

use cv_domain::app::{
    Command, CopyReason, DictationNotice, DictationPhase, FailureKind, FocusTarget, LiveMeeting,
    LiveState,
};
use cv_i18n::Arg;
use cv_platform_macos::pill::{self, PillClick, PillState};

use super::{Services, now_ms};

/// How long a message stays visible.
const NOTICE_MS: u64 = 2_200;
/// How long a meeting alert stays visible.
const ALERT_MS: u64 = 6_000;
/// How long the check mark stays after pasting.
const DONE_MS: u64 = 900;
/// Refresh period: fast enough for a smooth waveform.
const TICK: Duration = Duration::from_millis(33);
/// While nothing happens (no dictation, meeting, message or call offer) the loop sleeps until
/// the state changes ([`wake`]), checking at least this often (settings, language).
const IDLE_TICK: Duration = Duration::from_secs(1);

static WAKE: OnceLock<(Sender<()>, Receiver<()>)> = OnceLock::new();

fn wake_channel() -> &'static (Sender<()>, Receiver<()>) {
    WAKE.get_or_init(|| bounded(1))
}

/// Tells the pill loop that the live state changed (cheap; never blocks).
pub fn wake() {
    let _ = wake_channel().0.try_send(());
}

/// True when the pill shows nothing that moves or expires (a message counts until it is
/// gone).
fn is_still(s: &LiveState, now: u64) -> bool {
    matches!(s.dictation, DictationPhase::Idle)
        && s.meeting.is_none()
        && s.notice
            .as_ref()
            .is_none_or(|(_, at)| now.saturating_sub(*at) > NOTICE_MS)
        && s.call_suggestion.is_none()
        && s.meeting_alert
            .as_ref()
            .is_none_or(|(_, at)| now.saturating_sub(*at) > ALERT_MS)
}

/// The pill's text for a meeting alert.
fn alert_text(sv: &Services, alert: cv_domain::app::MeetingAlert) -> String {
    let (key, _, count) = cv_ui::format::meeting_alert_keys(alert);
    match count {
        Some(n) => sv.t_args(key, &[("count", Arg::Num(f64::from(n)))]),
        None => sv.t(key),
    }
}

fn failure_key(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::Microphone => "pill-error-microphone",
        FailureKind::MicrophonePermission => "pill-error-microphone-permission",
        FailureKind::ModelNotReady => "pill-error-model-not-ready",
        FailureKind::Transcription => "pill-error-transcription",
        FailureKind::Storage
        | FailureKind::AiOffline
        | FailureKind::AiAuth
        | FailureKind::AiModelNotFound
        | FailureKind::AiRateLimited
        | FailureKind::AiOther
        | FailureKind::AiBilling
        | FailureKind::AiRefused
        | FailureKind::AiNoKey
        | FailureKind::AiBusy => "pill-error-generic",
    }
}

fn notice_state(sv: &Services, n: &DictationNotice, age: u64) -> Option<PillState> {
    let msg = |key: &str, error: bool, shake: bool| PillState::Message {
        text: sv.t(key),
        error,
        shake,
    };
    match n {
        DictationNotice::Pasted => (age < DONE_MS).then_some(PillState::Done),
        _ if age >= NOTICE_MS => None,
        DictationNotice::CopiedOnly(CopyReason::NoAccessibility) => {
            Some(msg("pill-copied-no-accessibility", true, false))
        }
        DictationNotice::CopiedOnly(CopyReason::AppChanged | CopyReason::NoTarget) => {
            Some(msg("pill-copied-app-changed", false, false))
        }
        DictationNotice::CopiedOnly(_) => Some(msg("pill-copied", false, false)),
        DictationNotice::Cancelled => Some(msg("pill-cancelled", false, false)),
        DictationNotice::NothingHeard => Some(msg("pill-nothing-heard", false, true)),
        DictationNotice::Failed(k) => Some(msg(failure_key(*k), true, false)),
    }
}

fn elapsed(since_ms: u64, now: u64) -> String {
    let secs = now.saturating_sub(since_ms) / 1000;
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn resting_hint(sv: &Services) -> String {
    let hotkey = sv.settings().dictation.hotkey;
    let shortcut = sv
        .i18n
        .read()
        .map(|i| cv_ui::format::format_hotkey(&i, &hotkey))
        .unwrap_or_default();
    sv.t_args("pill-resting-hint", &[("shortcut", Arg::from(shortcut))])
}

/// What the pill should show for a given state. Dictation wins over everything (it also works
/// during a meeting), then recent messages, then the meeting, then the resting bar.
pub fn content(sv: &Services, s: &LiveState, now: u64) -> PillState {
    match s.dictation {
        DictationPhase::Recording { .. } => {
            return PillState::Recording {
                level: s.input_level,
                preview: s.dictation_preview.clone(),
            };
        }
        DictationPhase::Transcribing => return PillState::Transcribing,
        DictationPhase::Idle => {}
    }
    if let Some((n, at)) = &s.notice
        && let Some(state) = notice_state(sv, n, now.saturating_sub(*at))
    {
        return state;
    }
    if let Some((alert, at)) = &s.meeting_alert
        && now.saturating_sub(*at) < ALERT_MS
    {
        return PillState::Message {
            text: alert_text(sv, *alert),
            error: alert.is_error(),
            shake: false,
        };
    }
    if let Some(m) = &s.meeting {
        if m.mic_lost {
            // Stays visible as long as the microphone is missing.
            return PillState::Message {
                text: alert_text(sv, cv_domain::app::MeetingAlert::MicLost),
                error: true,
                shake: false,
            };
        }
        let time = Arg::from(elapsed(0, m.elapsed_ms(now)));
        if let Some(since) = m.paused_since_ms
            && m.offers_resume(now)
        {
            let paused_for = now.saturating_sub(since);
            let text = if paused_for >= LiveMeeting::PAUSE_REMINDER_MS {
                let hours = paused_for / 3_600_000;
                sv.t_args("pill-paused-reminder", &[("hours", Arg::Num(hours as f64))])
            } else if m.paused_by_sleep {
                sv.t("pill-paused-sleep")
            } else {
                sv.t_args("pill-meeting-paused", &[("time", time)])
            };
            return PillState::Suggest {
                text,
                action: sv.t("pill-resume"),
            };
        }
        if m.is_paused() {
            return PillState::Meeting {
                label: sv.t_args("pill-meeting-paused", &[("time", time)]),
                hint: sv.t("pill-meeting-paused-hint"),
                level: 0.0,
            };
        }
        return PillState::Meeting {
            label: sv.t_args("pill-meeting", &[("time", time)]),
            hint: sv.t("pill-meeting-hint"),
            level: s.meeting_level,
        };
    }
    if let Some(app) = &s.call_suggestion {
        let text = if app.is_empty() {
            sv.t("pill-call-detected")
        } else {
            sv.t_args("pill-call-detected-app", &[("app", Arg::from(app.clone()))])
        };
        return PillState::Suggest {
            text,
            action: sv.t("pill-call-record"),
        };
    }
    if sv.settings().dictation.show_resting_pill {
        PillState::Resting {
            hint: resting_hint(sv),
        }
    } else {
        PillState::Hidden
    }
}

/// Installs the pill and starts its refresh thread.
pub fn spawn(sv: Services) -> anyhow::Result<()> {
    let click_sv = sv.clone();
    pill::install(move |click| on_click(&click_sv, click));
    thread::Builder::new()
        .name("vc-pill".into())
        .spawn(move || {
            let mut last = PillState::Hidden;
            let wake = &wake_channel().1;
            loop {
                let state = sv.state.get();
                let next = content(&sv, &state, now_ms());
                if next != last {
                    pill::set(next.clone());
                    last = next;
                }
                if is_still(&state, now_ms()) {
                    let _ = wake.recv_timeout(IDLE_TICK);
                } else {
                    thread::sleep(TICK);
                }
            }
        })?;
    Ok(())
}

/// Clicks: ✕ cancels and ✓ finishes a dictation; the capsule starts a dictation when resting.
/// During a meeting (and no dictation) any click shows the floating meeting panel — it never
/// stops the recording.
fn on_click(sv: &Services, click: PillClick) {
    let state = sv.state.get();
    let dictating = !matches!(state.dictation, DictationPhase::Idle);
    match click {
        PillClick::Cancel if dictating => {
            let _ = sv.commands.send(Command::CancelDictation);
        }
        PillClick::Confirm if dictating => {
            let _ = sv.commands.send(Command::StopDictation);
        }
        _ if dictating => {}
        PillClick::StartMeeting => {
            let _ = sv.commands.send(Command::StartMeeting);
        }
        PillClick::OpenApp => {
            sv.set_state(|s| s.focus_request = Some((FocusTarget::Main, now_ms())));
            cv_platform_macos::shell::activate_app();
        }
        // A paused meeting: ✕ hides the offer to resume (it comes back after a while), the
        // button resumes.
        PillClick::Cancel
            if state
                .meeting
                .as_ref()
                .is_some_and(|m| m.offers_resume(now_ms())) =>
        {
            sv.set_state(|s| {
                if let Some(m) = s.meeting.as_mut() {
                    m.resume_offer_hidden_at = Some(now_ms());
                }
            });
        }
        PillClick::Confirm
            if state
                .meeting
                .as_ref()
                .is_some_and(|m| m.offers_resume(now_ms())) =>
        {
            let _ = sv.commands.send(Command::SetMeetingPaused(false));
        }
        PillClick::Cancel if state.call_suggestion.is_some() && state.meeting.is_none() => {
            let _ = sv.commands.send(Command::DismissCallSuggestion);
        }
        _ if state.call_suggestion.is_some() && state.meeting.is_none() => {
            let _ = sv.commands.send(Command::StartMeeting);
        }
        _ => {
            if let Some(m) = state.meeting {
                // Show the floating panel again (the user may have closed it); the main window
                // stays where it is, so nothing private pops up during a screen share.
                sv.set_state(|s| {
                    s.focus_request = Some((FocusTarget::MeetingPanel(m.id), now_ms()))
                });
            } else {
                let _ = sv.commands.send(Command::ToggleDictation);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{NOTICE_MS, elapsed, is_still};
    use cv_domain::app::{DictationNotice, DictationPhase, LiveState};

    #[test]
    fn the_pill_loop_only_rests_when_nothing_moves() {
        let mut s = LiveState::default();
        assert!(is_still(&s, 10_000));
        s.notice = Some((DictationNotice::Pasted, 10_000));
        assert!(!is_still(&s, 10_500));
        assert!(is_still(&s, 10_001 + NOTICE_MS));
        s.dictation = DictationPhase::Transcribing;
        assert!(!is_still(&s, 100_000));
        s.dictation = DictationPhase::Idle;
        s.call_suggestion = Some("Zoom".into());
        assert!(!is_still(&s, 100_000));
    }

    #[test]
    fn elapsed_formats_minutes_and_hours() {
        assert_eq!(elapsed(0, 65_000), "1:05");
        assert_eq!(elapsed(0, 3_725_000), "1:02:05");
        assert_eq!(elapsed(10, 0), "0:00");
    }
}
