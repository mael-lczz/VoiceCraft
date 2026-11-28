//! Output volume of the default output device, to lower it while the user dictates (the
//! microphone then hears less of what the Mac plays) and put it back afterwards.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectID, AudioObjectIsPropertySettable,
    AudioObjectPropertyAddress, AudioObjectSetPropertyData,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};

/// `kAudioHardwareServiceDeviceProperty_VirtualMainVolume` ('vmvc'): the volume slider of the
/// menu bar, 0–1, available on most output devices.
const VIRTUAL_MAIN_VOLUME: u32 = 0x766d_7663;

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn default_output() -> Option<AudioObjectID> {
    let mut addr = address(
        kAudioHardwarePropertyDefaultOutputDevice,
        kAudioObjectPropertyScopeGlobal,
    );
    let mut device: AudioObjectID = 0;
    let mut size = size_of::<AudioObjectID>() as u32;
    // SAFETY: the property is an AudioObjectID; buffer and size match.
    let status = unsafe {
        AudioObjectGetPropertyData(
            kAudioObjectSystemObject as AudioObjectID,
            NonNull::from(&mut addr),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut device).cast(),
        )
    };
    (status == 0 && device != 0).then_some(device)
}

/// Current output volume (0–1), if the default output device has a volume.
pub fn volume() -> Option<f32> {
    let device = default_output()?;
    let mut addr = address(VIRTUAL_MAIN_VOLUME, kAudioObjectPropertyScopeOutput);
    let mut value: f32 = 0.0;
    let mut size = size_of::<f32>() as u32;
    // SAFETY: the property is a Float32; buffer and size match.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&mut addr),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

/// Sets the output volume (0–1). Returns false when the device has no settable volume.
pub fn set_volume(value: f32) -> bool {
    let Some(device) = default_output() else {
        return false;
    };
    let mut addr = address(VIRTUAL_MAIN_VOLUME, kAudioObjectPropertyScopeOutput);
    let mut settable: u8 = 0;
    // SAFETY: valid address and output flag.
    let status = unsafe {
        AudioObjectIsPropertySettable(
            device,
            NonNull::from(&mut addr),
            NonNull::from(&mut settable),
        )
    };
    if status != 0 || settable == 0 {
        return false;
    }
    let mut v = value.clamp(0.0, 1.0);
    // SAFETY: the property is a Float32; data and size match.
    let status = unsafe {
        AudioObjectSetPropertyData(
            device,
            NonNull::from(&mut addr),
            0,
            std::ptr::null::<c_void>(),
            size_of::<f32>() as u32,
            NonNull::from(&mut v).cast(),
        )
    };
    status == 0
}

/// Volume while dictating: a fifth of the current one, at most 10 %.
pub fn ducked(current: f32) -> f32 {
    (current * 0.2).min(0.1)
}

#[cfg(test)]
mod tests {
    use super::ducked;

    #[test]
    fn ducked_volume_is_low_but_never_louder() {
        assert!((ducked(0.5) - 0.1).abs() < 1e-6);
        assert!((ducked(0.2) - 0.04).abs() < 1e-6);
        assert_eq!(ducked(0.0), 0.0);
    }
}
