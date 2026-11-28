//! Meeting detection signals: is another process using the microphone, and is a known call
//! app running.

use std::ptr::NonNull;

use objc2_app_kit::NSWorkspace;
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress,
    kAudioDevicePropertyDeviceIsRunningSomewhere, kAudioHardwarePropertyDefaultInputDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
};

/// A call or meeting app (browsers count as one kind, for web meetings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallApp {
    Zoom,
    Teams,
    Webex,
    FaceTime,
    Slack,
    Discord,
    Skype,
    Browser,
}

impl CallApp {
    /// Product name, or "" for browsers.
    pub fn display_name(self) -> &'static str {
        match self {
            CallApp::Zoom => "Zoom",
            CallApp::Teams => "Teams",
            CallApp::Webex => "Webex",
            CallApp::FaceTime => "FaceTime",
            CallApp::Slack => "Slack",
            CallApp::Discord => "Discord",
            CallApp::Skype => "Skype",
            CallApp::Browser => "",
        }
    }
}

/// Maps a bundle identifier to a call app.
fn classify(bundle_id: &str) -> Option<CallApp> {
    Some(match bundle_id {
        "us.zoom.xos" => CallApp::Zoom,
        "com.microsoft.teams2" | "com.microsoft.teams" => CallApp::Teams,
        "com.cisco.webexmeetingsapp" | "Cisco-Systems.Spark" => CallApp::Webex,
        "com.apple.FaceTime" => CallApp::FaceTime,
        "com.tinyspeck.slackmacgap" => CallApp::Slack,
        "com.hnc.Discord" => CallApp::Discord,
        "com.skype.skype" => CallApp::Skype,
        "com.google.Chrome"
        | "com.apple.Safari"
        | "company.thebrowser.Browser"
        | "com.microsoft.edgemac"
        | "org.mozilla.firefox"
        | "com.brave.Browser" => CallApp::Browser,
        _ => return None,
    })
}

/// Picks the best app: a dedicated call app wins over a browser.
fn best<I: IntoIterator<Item = CallApp>>(apps: I) -> Option<CallApp> {
    let mut found = None;
    for app in apps {
        if app != CallApp::Browser {
            return Some(app);
        }
        found = Some(app);
    }
    found
}

/// The call app currently running, preferring a dedicated app over a browser.
pub fn running_call_app() -> Option<CallApp> {
    let apps = NSWorkspace::sharedWorkspace().runningApplications();
    best(
        apps.iter()
            .filter_map(|a| a.bundleIdentifier())
            .filter_map(|id| classify(&id.to_string())),
    )
}

fn read_u32(object: AudioObjectID, selector: u32) -> Option<u32> {
    let mut addr = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: valid address; the output buffer is a u32 of the declared size, which is the
    // type Core Audio stores for these properties.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut addr),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

/// True when the default input device is running somewhere (some process is capturing).
///
/// Note: this is also true while VoiceCraft itself records, so call it when idle.
pub fn input_in_use_by_others() -> bool {
    read_u32(
        kAudioObjectSystemObject as AudioObjectID,
        kAudioHardwarePropertyDefaultInputDevice,
    )
    .filter(|&device| device != 0)
    .and_then(|device| read_u32(device, kAudioDevicePropertyDeviceIsRunningSomewhere))
    .is_some_and(|running| running != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_known_apps() {
        assert_eq!(classify("us.zoom.xos"), Some(CallApp::Zoom));
        assert_eq!(classify("com.microsoft.teams2"), Some(CallApp::Teams));
        assert_eq!(classify("com.microsoft.teams"), Some(CallApp::Teams));
        assert_eq!(classify("Cisco-Systems.Spark"), Some(CallApp::Webex));
        assert_eq!(classify("com.apple.FaceTime"), Some(CallApp::FaceTime));
        assert_eq!(classify("org.mozilla.firefox"), Some(CallApp::Browser));
        assert_eq!(classify("com.brave.Browser"), Some(CallApp::Browser));
        assert_eq!(classify("com.example.other"), None);
    }

    #[test]
    fn dedicated_app_beats_browser() {
        assert_eq!(
            best([CallApp::Browser, CallApp::Zoom, CallApp::Browser]),
            Some(CallApp::Zoom)
        );
        assert_eq!(best([CallApp::Browser]), Some(CallApp::Browser));
        assert_eq!(best([]), None);
    }

    #[test]
    fn browser_has_no_display_name() {
        assert_eq!(CallApp::Browser.display_name(), "");
        assert_eq!(CallApp::Zoom.display_name(), "Zoom");
    }
}
