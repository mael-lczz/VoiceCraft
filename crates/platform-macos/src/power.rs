//! Keeping the Mac awake while VoiceCraft records or transcribes.
//!
//! The idle sleep of the system is held off; the screen may still go dark, and closing the lid
//! of a laptop still puts it to sleep (macOS does not let an app prevent that).

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

/// While this value lives, the Mac does not go to sleep on its own. Drop it to let it sleep
/// again. Keep it on the thread that made it.
#[derive(Debug)]
pub struct KeepAwake {
    activity: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl KeepAwake {
    /// `reason` is shown by `pmset -g assertions` (for support, not to the user).
    pub fn new(reason: &str) -> Self {
        let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
            NSActivityOptions::UserInitiated,
            &NSString::from_str(reason),
        );
        Self { activity }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        // SAFETY: the object is the one `beginActivityWithOptions:reason:` returned.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.activity) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_and_releases_the_sleep_assertion() {
        let reason = "VoiceCraft test: keep awake";
        let listed = || {
            std::process::Command::new("/usr/bin/pmset")
                .args(["-g", "assertions"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains(reason))
                .unwrap_or(false)
        };
        let awake = KeepAwake::new(reason);
        assert!(listed(), "the assertion is listed by pmset");
        drop(awake);
        assert!(!listed(), "and removed afterwards");
    }
}
