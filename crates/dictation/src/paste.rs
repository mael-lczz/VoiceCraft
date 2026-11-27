//! Paste decision: paste into the target app, or only leave the text on the pasteboard.

/// Why the text is only copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The user enabled "copy only".
    Setting,
    /// Accessibility is not granted, so no paste keystroke can be sent.
    NoAccessibility,
    /// The frontmost app is no longer the one that had focus at the start.
    AppChanged,
    /// There was no target app (or none can be identified now).
    NoTarget,
    /// The pasteboard was modified by someone else meanwhile; do not overwrite or restore it.
    PasteboardBusy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteDecision {
    Paste,
    CopyOnly(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasteContext {
    pub target_pid_at_start: Option<i32>,
    pub frontmost_pid_now: Option<i32>,
    pub accessibility_granted: bool,
    pub copy_only_setting: bool,
    pub pasteboard_changed_since_start: bool,
}

/// Decides how to deliver the text. Checks run in a fixed priority order.
#[must_use]
pub fn decide(ctx: &PasteContext) -> PasteDecision {
    if ctx.copy_only_setting {
        return PasteDecision::CopyOnly(Reason::Setting);
    }
    if !ctx.accessibility_granted {
        return PasteDecision::CopyOnly(Reason::NoAccessibility);
    }
    match (ctx.target_pid_at_start, ctx.frontmost_pid_now) {
        (Some(start), Some(now)) if start == now => {}
        (Some(_), Some(_)) => return PasteDecision::CopyOnly(Reason::AppChanged),
        _ => return PasteDecision::CopyOnly(Reason::NoTarget),
    }
    if ctx.pasteboard_changed_since_start {
        return PasteDecision::CopyOnly(Reason::PasteboardBusy);
    }
    PasteDecision::Paste
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> PasteContext {
        PasteContext {
            target_pid_at_start: Some(10),
            frontmost_pid_now: Some(10),
            accessibility_granted: true,
            copy_only_setting: false,
            pasteboard_changed_since_start: false,
        }
    }

    #[test]
    fn pastes_when_everything_is_fine() {
        assert_eq!(decide(&ok()), PasteDecision::Paste);
    }

    #[test]
    fn setting_wins_over_everything() {
        let ctx = PasteContext {
            copy_only_setting: true,
            accessibility_granted: false,
            target_pid_at_start: None,
            ..ok()
        };
        assert_eq!(decide(&ctx), PasteDecision::CopyOnly(Reason::Setting));
    }

    #[test]
    fn no_accessibility() {
        let ctx = PasteContext {
            accessibility_granted: false,
            ..ok()
        };
        assert_eq!(
            decide(&ctx),
            PasteDecision::CopyOnly(Reason::NoAccessibility)
        );
    }

    #[test]
    fn app_changed() {
        let ctx = PasteContext {
            frontmost_pid_now: Some(11),
            ..ok()
        };
        assert_eq!(decide(&ctx), PasteDecision::CopyOnly(Reason::AppChanged));
    }

    #[test]
    fn no_target() {
        let a = PasteContext {
            target_pid_at_start: None,
            ..ok()
        };
        let b = PasteContext {
            frontmost_pid_now: None,
            ..ok()
        };
        assert_eq!(decide(&a), PasteDecision::CopyOnly(Reason::NoTarget));
        assert_eq!(decide(&b), PasteDecision::CopyOnly(Reason::NoTarget));
    }

    #[test]
    fn pasteboard_busy() {
        let ctx = PasteContext {
            pasteboard_changed_since_start: true,
            ..ok()
        };
        assert_eq!(
            decide(&ctx),
            PasteDecision::CopyOnly(Reason::PasteboardBusy)
        );
    }

    #[test]
    fn app_changed_beats_pasteboard_busy() {
        let ctx = PasteContext {
            frontmost_pid_now: Some(2),
            pasteboard_changed_since_start: true,
            ..ok()
        };
        assert_eq!(decide(&ctx), PasteDecision::CopyOnly(Reason::AppChanged));
    }
}
