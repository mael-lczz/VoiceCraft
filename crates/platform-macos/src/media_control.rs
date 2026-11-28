//! Pause music while dictating: Apple Music and Spotify, only when running and playing.
//!
//! Apps are looked up with `NSWorkspace` first so they are never launched. Commands go
//! through `NSAppleScript`; each call builds its own script object, so these functions can be
//! called from any background thread. Scripts are wrapped in `with timeout of 2 seconds`.
//! The first call triggers the macOS Automation permission prompt for each app.

use objc2::AnyThread;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSAppleScript, NSString};

/// A music app we can pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicApp {
    Music,
    Spotify,
}

impl MusicApp {
    const ALL: [MusicApp; 2] = [MusicApp::Music, MusicApp::Spotify];

    fn bundle_id(self) -> &'static str {
        match self {
            MusicApp::Music => "com.apple.Music",
            MusicApp::Spotify => "com.spotify.client",
        }
    }
}

fn is_running(app: MusicApp) -> bool {
    let id = NSString::from_str(app.bundle_id());
    !NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|a| a.bundleIdentifier().is_some_and(|b| b.isEqualToString(&id)))
        .collect::<Vec<_>>()
        .is_empty()
}

fn pause_script(app: MusicApp) -> String {
    format!(
        "with timeout of 2 seconds\n\
         tell application id \"{}\"\n\
         if player state is playing then\n\
         pause\n\
         return \"paused\"\n\
         end if\n\
         return \"idle\"\n\
         end tell\n\
         end timeout",
        app.bundle_id()
    )
}

fn resume_script(app: MusicApp) -> String {
    format!(
        "with timeout of 2 seconds\n\
         tell application id \"{}\" to play\n\
         end timeout",
        app.bundle_id()
    )
}

/// Runs a script and returns its string result, or `None` on any error.
fn run(source: &str) -> Option<String> {
    let source = NSString::from_str(source);
    let script = NSAppleScript::initWithSource(NSAppleScript::alloc(), &source)?;
    let mut error = None;
    // SAFETY: the error dictionary type matches the declared generic (NSString -> AnyObject).
    let result = unsafe { script.executeAndReturnError(Some(&mut error)) };
    if error.is_some() {
        return None;
    }
    result.stringValue().map(|s| s.to_string())
}

/// Pauses every running music app that is currently playing; returns the ones paused.
pub fn pause_playing_music() -> Vec<MusicApp> {
    MusicApp::ALL
        .into_iter()
        .filter(|&app| is_running(app))
        .filter(|&app| run(&pause_script(app)).as_deref() == Some("paused"))
        .collect()
}

/// Resumes the apps returned by [`pause_playing_music`] (if still running).
pub fn resume(apps: &[MusicApp]) {
    for &app in apps {
        if is_running(app) {
            let _ = run(&resume_script(app));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_target_the_right_app_with_timeout() {
        let s = pause_script(MusicApp::Spotify);
        assert!(s.contains("com.spotify.client"));
        assert!(s.starts_with("with timeout of 2 seconds"));
        assert!(s.contains("pause"));
        let r = resume_script(MusicApp::Music);
        assert!(r.contains("com.apple.Music") && r.contains("play"));
    }

    #[test]
    fn resume_nothing_is_a_noop() {
        resume(&[]);
    }
}
