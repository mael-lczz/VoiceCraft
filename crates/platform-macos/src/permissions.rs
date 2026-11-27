//! Microphone and Accessibility permissions.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_app_kit::NSWorkspace;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
use objc2_foundation::{NSString, NSURL};

/// State of a permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionState {
    Granted,
    Denied,
    NotAsked,
}

/// A System Settings privacy pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyPane {
    Microphone,
    Accessibility,
    AudioCapture,
}

/// Microphone permission state.
pub fn microphone() -> PermissionState {
    // SAFETY: reading a framework constant.
    let Some(media) = (unsafe { AVMediaTypeAudio }) else {
        return PermissionState::Denied;
    };
    // SAFETY: valid media type.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) };
    if status == AVAuthorizationStatus::Authorized {
        PermissionState::Granted
    } else if status == AVAuthorizationStatus::NotDetermined {
        PermissionState::NotAsked
    } else {
        PermissionState::Denied
    }
}

/// Shows the system microphone prompt; `done(granted)` runs on an arbitrary thread.
pub fn request_microphone(done: impl Fn(bool) + Send + Sync + 'static) {
    // SAFETY: reading a framework constant.
    let Some(media) = (unsafe { AVMediaTypeAudio }) else {
        done(false);
        return;
    };
    let block = RcBlock::new(move |granted: Bool| done(granted.as_bool()));
    // SAFETY: valid media type and completion block.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &block) };
}

/// Accessibility permission (needed to paste into other apps and read the shortcut).
pub fn accessibility() -> PermissionState {
    // SAFETY: plain query with no arguments.
    if unsafe { objc2_application_services::AXIsProcessTrusted() } {
        PermissionState::Granted
    } else {
        PermissionState::Denied
    }
}

/// Asks macOS to show its Accessibility prompt. Returns the current state.
pub fn request_accessibility() -> PermissionState {
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let value = CFBoolean::new(true);
    let dict = CFDictionary::<CFString, CFBoolean>::from_slices(&[&*key], &[value]);
    // SAFETY: dictionary with the documented option key and a CFBoolean value.
    let trusted = unsafe {
        objc2_application_services::AXIsProcessTrustedWithOptions(Some(dict.as_opaque()))
    };
    if trusted {
        PermissionState::Granted
    } else {
        PermissionState::Denied
    }
}

/// Opens the matching pane of System Settings.
pub fn open_privacy_pane(pane: PrivacyPane) -> bool {
    let anchor = match pane {
        PrivacyPane::Microphone => "Privacy_Microphone",
        PrivacyPane::Accessibility => "Privacy_Accessibility",
        PrivacyPane::AudioCapture => "Privacy_AudioCapture",
    };
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{anchor}");
    match NSURL::URLWithString(&NSString::from_str(&url)) {
        Some(url) => NSWorkspace::sharedWorkspace().openURL(&url),
        None => false,
    }
}
