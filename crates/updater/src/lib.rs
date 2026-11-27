//! cv-updater — update policy. An update never installs while CraftVoice records, dictates
//! or transcribes: it waits for the activity to end (or for the next launch).
//! The Sparkle bridge itself lives in `cv-platform-macos::sparkle`.
#![forbid(unsafe_code)]

use cv_domain::{Activity, ActivitySnapshot};

/// What to do with an update that is ready to install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallDecision {
    /// Nothing is running: install now.
    InstallNow,
    /// Something is running: the install callback will run when everything is idle.
    Postponed,
}

/// True when installing now would interrupt the user.
pub fn must_postpone(activity: &ActivitySnapshot) -> bool {
    activity.is_busy()
}

/// Decides whether to install now; when postponed, `install` runs once the app is idle.
pub fn request_install(activity: &Activity, install: Box<dyn FnOnce() + Send>) -> InstallDecision {
    if must_postpone(&activity.snapshot()) {
        activity.when_idle(install);
        InstallDecision::Postponed
    } else {
        InstallDecision::InstallNow
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::ActivityKind;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn counter() -> (Arc<AtomicUsize>, Box<dyn FnOnce() + Send>) {
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        (
            n,
            Box::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }),
        )
    }

    #[test]
    fn installs_immediately_when_idle() {
        let activity = Activity::new();
        let (n, f) = counter();
        assert_eq!(request_install(&activity, f), InstallDecision::InstallNow);
        assert_eq!(n.load(Ordering::SeqCst), 0, "the caller installs itself");
    }

    #[test]
    fn update_is_postponed_while_recording_or_transcribing() {
        for kinds in [
            vec![ActivityKind::Recording],
            vec![ActivityKind::Transcribing],
            vec![ActivityKind::Dictating],
            vec![ActivityKind::Recording, ActivityKind::Transcribing],
        ] {
            let activity = Activity::new();
            let guards: Vec<_> = kinds.iter().map(|k| activity.begin(*k)).collect();
            let (n, f) = counter();
            assert_eq!(request_install(&activity, f), InstallDecision::Postponed);
            assert_eq!(
                n.load(Ordering::SeqCst),
                0,
                "must not install during activity"
            );
            let mut guards = guards;
            while guards.len() > 1 {
                guards.pop();
                assert_eq!(n.load(Ordering::SeqCst), 0, "still busy");
            }
            drop(guards);
            assert_eq!(n.load(Ordering::SeqCst), 1, "installs once idle");
        }
    }

    #[test]
    fn transcription_after_recording_keeps_it_postponed() {
        let activity = Activity::new();
        let rec = activity.begin(ActivityKind::Recording);
        let (n, f) = counter();
        assert_eq!(request_install(&activity, f), InstallDecision::Postponed);
        let tr = activity.begin(ActivityKind::Transcribing);
        drop(rec);
        assert_eq!(n.load(Ordering::SeqCst), 0);
        drop(tr);
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }
}
