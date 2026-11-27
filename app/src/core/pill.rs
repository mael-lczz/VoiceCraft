//! Drives the recording pill from the live state, and routes pill clicks.

use std::thread;
use std::time::Duration;

use cv_domain::app::{
    CopyReason, DictationNotice, DictationPhase, FailureKind, FocusTarget, LiveState,
};
use cv_i18n::Arg;
use cv_platform_macos::shell::{self, PillClick, PillContent};

use super::{Services, now_ms};

/// How long a notice stays visible.
const NOTICE_MS: u64 = 2_200;
const TICK: Duration = Duration::from_millis(66);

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
        | FailureKind::AiOther => "pill-error-generic",
    }
}

fn notice_key(n: &DictationNotice) -> &'static str {
    match n {
        DictationNotice::Pasted => "pill-pasted",
        DictationNotice::CopiedOnly(CopyReason::Setting) => "pill-copied",
        DictationNotice::CopiedOnly(CopyReason::NoAccessibility) => "pill-copied-no-accessibility",
        DictationNotice::CopiedOnly(CopyReason::AppChanged | CopyReason::NoTarget) => {
            "pill-copied-app-changed"
        }
        DictationNotice::CopiedOnly(CopyReason::PasteboardBusy) => "pill-copied",
        DictationNotice::Cancelled => "pill-cancelled",
        DictationNotice::NothingHeard => "pill-nothing-heard",
        DictationNotice::Failed(k) => failure_key(*k),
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

/// What the pill should show for a given state.
pub fn content(sv: &Services, s: &LiveState, now: u64) -> PillContent {
    match s.dictation {
        DictationPhase::Recording { .. } => {
            return PillContent::Recording {
                level: s.input_level,
                label: sv.t("pill-recording"),
            };
        }
        DictationPhase::Transcribing => {
            return PillContent::Text {
                label: sv.t("pill-transcribing"),
            };
        }
        DictationPhase::Idle => {}
    }
    if let Some((n, at)) = &s.notice
        && now.saturating_sub(*at) < NOTICE_MS
        && *n != DictationNotice::Pasted
    {
        return PillContent::Text {
            label: sv.t(notice_key(n)),
        };
    }
    if let Some(m) = &s.meeting {
        let time = elapsed(m.started_at_ms, now);
        return PillContent::Meeting {
            label: sv.t_args("pill-meeting", &[("time", Arg::from(time))]),
            hint: sv.t("pill-meeting-hint"),
        };
    }
    PillContent::Hidden
}

/// Installs the pill and starts its refresh thread.
pub fn spawn(sv: Services) -> anyhow::Result<()> {
    let click_sv = sv.clone();
    shell::pill_install(move |click| on_click(&click_sv, click));
    thread::Builder::new()
        .name("cv-pill".into())
        .spawn(move || {
            let mut last = PillContent::Hidden;
            loop {
                let next = content(&sv, &sv.state.get(), now_ms());
                if next != last {
                    shell::pill_set(next.clone());
                    last = next;
                }
                thread::sleep(TICK);
            }
        })?;
    Ok(())
}

/// Any activation of the pill during a meeting opens (or raises) the meeting window.
/// It never stops the recording.
fn on_click(sv: &Services, _click: PillClick) {
    if let Some(m) = sv.state.get().meeting {
        sv.set_state(|s| s.focus_request = Some((FocusTarget::MeetingWindow(m.id), now_ms())));
        shell::activate_app();
    }
}

#[cfg(test)]
mod tests {
    use super::elapsed;

    #[test]
    fn elapsed_formats_minutes_and_hours() {
        assert_eq!(elapsed(0, 65_000), "1:05");
        assert_eq!(elapsed(0, 3_725_000), "1:02:05");
        assert_eq!(elapsed(10, 0), "0:00");
    }
}
