//! Microphone, Accessibility and System Audio Recording permissions.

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

// System Audio Recording ("kTCCServiceAudioCapture") has no public status API: without it a
// process tap runs but only delivers silence. The TCC framework's preflight/request functions
// are looked up at run time; if they are missing, the state is reported as not asked.

const AUDIO_CAPTURE: &str = "kTCCServiceAudioCapture";
const RTLD_NOW: std::ffi::c_int = 2;

unsafe extern "C" {
    fn dlopen(path: *const std::ffi::c_char, mode: std::ffi::c_int) -> *mut std::ffi::c_void;
    fn dlsym(
        handle: *mut std::ffi::c_void,
        symbol: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_void;
}

type PreflightFn = unsafe extern "C" fn(*const CFString, *const std::ffi::c_void) -> i32;
type RequestFn = unsafe extern "C" fn(
    *const CFString,
    *const std::ffi::c_void,
    *const block2::Block<dyn Fn(u8)>,
);

/// Address of a TCC function, or 0.
fn tcc_symbol(name: &std::ffi::CStr) -> usize {
    static HANDLE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let handle = *HANDLE.get_or_init(|| {
        // SAFETY: loading a system framework by absolute path.
        unsafe {
            dlopen(
                c"/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC".as_ptr(),
                RTLD_NOW,
            ) as usize
        }
    });
    if handle == 0 {
        return 0;
    }
    // SAFETY: valid handle and NUL-terminated name.
    unsafe { dlsym(handle as *mut _, name.as_ptr()) as usize }
}

/// System Audio Recording permission (needed to hear the other participants of a meeting).
pub fn system_audio() -> PermissionState {
    let f = tcc_symbol(c"TCCAccessPreflight");
    if f == 0 {
        return PermissionState::NotAsked;
    }
    let service = CFString::from_static_str(AUDIO_CAPTURE);
    // SAFETY: the symbol has this signature (service name, no options).
    let status = unsafe {
        let preflight: PreflightFn = std::mem::transmute(f);
        preflight(&*service, std::ptr::null())
    };
    match status {
        0 => PermissionState::Granted,
        1 => PermissionState::Denied,
        _ => PermissionState::NotAsked,
    }
}

/// Shows the system prompt for System Audio Recording; `done(granted)` runs on an arbitrary
/// thread. Calls `done(false)` at once when the prompt cannot be shown.
pub fn request_system_audio(done: impl Fn(bool) + Send + Sync + 'static) {
    let f = tcc_symbol(c"TCCAccessRequest");
    if f == 0 {
        done(false);
        return;
    }
    let service = CFString::from_static_str(AUDIO_CAPTURE);
    let block = RcBlock::new(move |granted: u8| done(granted != 0));
    // SAFETY: the symbol has this signature (service, no options, completion block); the block
    // is copied by TCC before this call returns.
    unsafe {
        let request: RequestFn = std::mem::transmute(f);
        request(&*service, std::ptr::null(), &*block);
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
