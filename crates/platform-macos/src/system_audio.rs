//! System audio capture for meetings ("Them"): a Core Audio process tap (macOS 14.2+) on
//! every process except VoiceCraft, read through a private aggregate device.

use std::ffi::{CStr, c_void};
use std::ptr::NonNull;
use std::sync::Mutex;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_audio::{
    AudioDeviceCreateIOProcIDWithBlock, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID,
    AudioDeviceStart, AudioDeviceStop, AudioHardwareCreateAggregateDevice,
    AudioHardwareCreateProcessTap, AudioHardwareDestroyAggregateDevice,
    AudioHardwareDestroyProcessTap, AudioObjectGetPropertyData, AudioObjectID,
    AudioObjectPropertyAddress, CATapDescription, CATapMuteBehavior,
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceMainSubDeviceKey,
    kAudioAggregateDeviceNameKey, kAudioAggregateDeviceSubDeviceListKey,
    kAudioAggregateDeviceTapAutoStartKey, kAudioAggregateDeviceTapListKey,
    kAudioAggregateDeviceUIDKey, kAudioDevicePropertyDeviceUID,
    kAudioDevicePropertyNominalSampleRate, kAudioHardwarePropertyDefaultSystemOutputDevice,
    kAudioHardwarePropertyTranslatePIDToProcessObject, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject, kAudioSubDeviceUIDKey,
    kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey, kAudioTapPropertyFormat,
};
use objc2_core_audio_types::{AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp};
use objc2_core_foundation::{CFDictionary, CFString};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUUID};

/// Ring buffer length in seconds.
const RING_SECONDS: usize = 20;

/// Errors from the system audio tap.
#[derive(Debug, thiserror::Error)]
pub enum TapError {
    #[error("system audio capture is not available: {0}")]
    Unavailable(String),
    #[error("Core Audio error {status} in {step}")]
    Os { step: &'static str, status: i32 },
}

impl TapError {
    /// The kind of error, without free text (it can hold a device name).
    pub fn kind(&self) -> String {
        match self {
            Self::Unavailable(_) => "not available".into(),
            Self::Os { step, status } => format!("Core Audio error {status} in {step}"),
        }
    }
}

fn check(step: &'static str, status: i32) -> Result<(), TapError> {
    if status == 0 {
        Ok(())
    } else {
        Err(TapError::Os { step, status })
    }
}

fn address(selector: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Reads a plain-data property.
///
/// # Safety
/// `T` must be the exact plain-data type Core Audio stores for this property (all-zero is valid).
unsafe fn get_property<T: Copy>(
    object: AudioObjectID,
    selector: u32,
    qualifier: Option<&i32>,
    step: &'static str,
) -> Result<T, TapError> {
    let mut addr = address(selector);
    // SAFETY: `T` is plain data for which all-zero bytes are valid (caller guarantees).
    let mut value: T = unsafe { std::mem::zeroed() };
    let mut size = u32::try_from(size_of::<T>()).unwrap_or(0);
    let (q_size, q_ptr) = match qualifier {
        Some(q) => (size_of::<i32>() as u32, (q as *const i32).cast::<c_void>()),
        None => (0, std::ptr::null()),
    };
    // SAFETY: valid address, output buffer of the right size (caller guarantees the type).
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut addr),
            q_size,
            q_ptr,
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    check(step, status)?;
    Ok(value)
}

fn device_uid(device: AudioObjectID) -> Result<String, TapError> {
    let mut addr = address(kAudioDevicePropertyDeviceUID);
    let mut raw: *const CFString = std::ptr::null();
    let mut size = size_of::<*const CFString>() as u32;
    // SAFETY: the property is a retained CFStringRef written into `raw`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&mut addr),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut raw).cast(),
        )
    };
    check("device uid", status)?;
    let raw = NonNull::new(raw.cast_mut()).ok_or(TapError::Unavailable("no device uid".into()))?;
    // SAFETY: Core Audio returned a +1 CFString; we take ownership.
    let cf = unsafe { objc2_core_foundation::CFRetained::from_raw(raw) };
    Ok(cf.to_string())
}

fn key(k: &CStr) -> Retained<NSString> {
    NSString::from_str(k.to_str().unwrap_or_default())
}

fn obj<T: objc2::Message>(v: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: every Objective-C object is an AnyObject.
    unsafe { Retained::cast_unchecked(v) }
}

type IoBlock = RcBlock<
    dyn Fn(
        NonNull<AudioTimeStamp>,
        NonNull<AudioBufferList>,
        NonNull<AudioTimeStamp>,
        NonNull<AudioBufferList>,
        NonNull<AudioTimeStamp>,
    ),
>;

struct Shared {
    tx: Mutex<rtrb::Producer<f32>>,
}

/// A running system audio capture. Dropping it stops and removes the tap.
pub struct SystemAudioTap {
    tap: AudioObjectID,
    aggregate: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    rx: rtrb::Consumer<f32>,
    sample_rate: u32,
    channels: u16,
    _block: IoBlock,
}

impl std::fmt::Debug for SystemAudioTap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemAudioTap")
            .field("sample_rate", &self.sample_rate)
            .finish_non_exhaustive()
    }
}

// SAFETY: the tap only holds Core Audio object ids, the ring buffer consumer and a block that
// Core Audio calls on its own thread; all are safe to move between threads.
unsafe impl Send for SystemAudioTap {}

impl SystemAudioTap {
    /// Starts capturing the mixed output of every other app (mono).
    pub fn start() -> Result<Self, TapError> {
        // Exclude our own process (UI sounds).
        let pid = std::process::id() as i32;
        // SAFETY: the property is an AudioObjectID, qualified by a pid_t.
        let me: AudioObjectID = unsafe {
            get_property(
                kAudioObjectSystemObject as AudioObjectID,
                kAudioHardwarePropertyTranslatePIDToProcessObject,
                Some(&pid),
                "own process",
            )
        }?;
        let exclude: Retained<NSArray<NSNumber>> = if me == 0 {
            NSArray::new()
        } else {
            NSArray::from_retained_slice(&[NSNumber::new_u32(me)])
        };
        // SAFETY: documented initialiser; the description is configured before use.
        let desc = unsafe {
            CATapDescription::initMonoGlobalTapButExcludeProcesses(
                CATapDescription::alloc(),
                &exclude,
            )
        };
        let tap_uuid = NSUUID::new();
        // SAFETY: setters on an owned description.
        unsafe {
            desc.setUUID(&tap_uuid);
            desc.setPrivate(true);
            desc.setMuteBehavior(CATapMuteBehavior::Unmuted);
            desc.setName(&NSString::from_str("VoiceCraft meeting"));
        }
        let mut tap: AudioObjectID = 0;
        // SAFETY: valid description and output pointer.
        check("create tap", unsafe {
            AudioHardwareCreateProcessTap(Some(&desc), &mut tap)
        })?;

        match Self::open_device(tap, &tap_uuid.UUIDString().to_string()) {
            Ok(t) => Ok(t),
            Err(e) => {
                // SAFETY: destroying the tap we just created.
                unsafe { AudioHardwareDestroyProcessTap(tap) };
                Err(e)
            }
        }
    }

    fn open_device(tap: AudioObjectID, tap_uid: &str) -> Result<Self, TapError> {
        // SAFETY: kAudioTapPropertyFormat is an AudioStreamBasicDescription.
        let format: AudioStreamBasicDescription =
            unsafe { get_property(tap, kAudioTapPropertyFormat, None, "tap format") }?;
        let tap_rate = format.mSampleRate.round() as u32;
        let channels = format.mChannelsPerFrame.max(1);
        if tap_rate == 0 {
            return Err(TapError::Unavailable("tap has no sample rate".into()));
        }

        // SAFETY: the property is an AudioObjectID.
        let output: AudioObjectID = unsafe {
            get_property(
                kAudioObjectSystemObject as AudioObjectID,
                kAudioHardwarePropertyDefaultSystemOutputDevice,
                None,
                "default output",
            )
        }?;
        let output_uid = device_uid(output)?;

        let sub_device = NSDictionary::from_retained_objects(
            &[&*key(kAudioSubDeviceUIDKey)],
            &[obj(NSString::from_str(&output_uid))],
        );
        let sub_tap = NSDictionary::from_retained_objects(
            &[
                &*key(kAudioSubTapUIDKey),
                &*key(kAudioSubTapDriftCompensationKey),
            ],
            &[
                obj(NSString::from_str(tap_uid)),
                obj(NSNumber::new_bool(true)),
            ],
        );
        let aggregate_uid = NSUUID::new().UUIDString();
        let description = NSDictionary::from_retained_objects(
            &[
                &*key(kAudioAggregateDeviceNameKey),
                &*key(kAudioAggregateDeviceUIDKey),
                &*key(kAudioAggregateDeviceMainSubDeviceKey),
                &*key(kAudioAggregateDeviceIsPrivateKey),
                &*key(kAudioAggregateDeviceTapAutoStartKey),
                &*key(kAudioAggregateDeviceSubDeviceListKey),
                &*key(kAudioAggregateDeviceTapListKey),
            ],
            &[
                obj(NSString::from_str("VoiceCraft meeting capture")),
                obj(aggregate_uid),
                obj(NSString::from_str(&output_uid)),
                obj(NSNumber::new_bool(true)),
                obj(NSNumber::new_bool(true)),
                obj(NSArray::from_retained_slice(&[sub_device])),
                obj(NSArray::from_retained_slice(&[sub_tap])),
            ],
        );
        // SAFETY: NSDictionary is toll-free bridged with CFDictionary.
        let cf: &CFDictionary =
            unsafe { &*(Retained::as_ptr(&description).cast::<CFDictionary>()) };
        let mut aggregate: AudioObjectID = 0;
        // SAFETY: valid description and output pointer.
        check("create aggregate", unsafe {
            AudioHardwareCreateAggregateDevice(cf, NonNull::from(&mut aggregate))
        })?;

        // The tap announces its own format (often 48 kHz), but the aggregate device runs at the
        // output device's rate (44.1 kHz on built-in speakers) and delivers samples at that
        // rate. Trusting the tap's rate slowed "Them" down by ~9 % and lowered its pitch.
        // SAFETY: the property is a Float64.
        let device_rate: f64 = unsafe {
            get_property(
                aggregate,
                kAudioDevicePropertyNominalSampleRate,
                None,
                "aggregate rate",
            )
        }
        .unwrap_or(0.0);
        let sample_rate = if device_rate >= 8_000.0 {
            device_rate.round() as u32
        } else {
            tap_rate
        };
        let capacity = sample_rate as usize * channels as usize * RING_SECONDS;
        let (tx, rx) = rtrb::RingBuffer::<f32>::new(capacity);
        let shared = std::sync::Arc::new(Shared { tx: Mutex::new(tx) });
        let cb_shared = shared.clone();
        let block = RcBlock::new(
            move |_now: NonNull<AudioTimeStamp>,
                  input: NonNull<AudioBufferList>,
                  _in_time: NonNull<AudioTimeStamp>,
                  _output: NonNull<AudioBufferList>,
                  _out_time: NonNull<AudioTimeStamp>| {
                let Ok(mut tx) = cb_shared.tx.try_lock() else {
                    return;
                };
                // SAFETY: Core Audio passes a valid buffer list for the duration of the call.
                let list = unsafe { input.as_ref() };
                let first = list.mBuffers.as_ptr();
                for i in 0..list.mNumberBuffers as usize {
                    // SAFETY: the list holds `mNumberBuffers` contiguous buffers.
                    let buf = unsafe { &*first.add(i) };
                    if buf.mData.is_null() {
                        continue;
                    }
                    let n = buf.mDataByteSize as usize / size_of::<f32>();
                    // SAFETY: the tap delivers Float32 samples, `n` of them.
                    let data = unsafe { std::slice::from_raw_parts(buf.mData.cast::<f32>(), n) };
                    let ch = (buf.mNumberChannels as usize).max(1);
                    if ch == 1 {
                        for &s in data {
                            let _ = tx.push(s);
                        }
                    } else {
                        // Mix interleaved channels down to mono.
                        for frame in data.chunks_exact(ch) {
                            let _ = tx.push(frame.iter().sum::<f32>() / ch as f32);
                        }
                    }
                }
            },
        );
        let mut proc_id: AudioDeviceIOProcID = None;
        // SAFETY: the block is kept alive in the returned struct until the proc is destroyed.
        let status = unsafe {
            AudioDeviceCreateIOProcIDWithBlock(
                NonNull::from(&mut proc_id),
                aggregate,
                None,
                &*block as *const _ as *mut _,
            )
        };
        if let Err(e) = check("create io proc", status) {
            // SAFETY: destroying the aggregate we created.
            unsafe { AudioHardwareDestroyAggregateDevice(aggregate) };
            return Err(e);
        }
        // SAFETY: device and proc were just created.
        if let Err(e) = check("start", unsafe { AudioDeviceStart(aggregate, proc_id) }) {
            // SAFETY: cleanup of objects we own.
            unsafe {
                AudioDeviceDestroyIOProcID(aggregate, proc_id);
                AudioHardwareDestroyAggregateDevice(aggregate);
            }
            return Err(e);
        }
        Ok(Self {
            tap,
            aggregate,
            proc_id,
            rx,
            sample_rate,
            channels: 1,
            _block: block,
        })
    }

    /// Sample rate of the captured (mono) stream.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Always 1: channels are mixed down in the callback.
    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Moves every captured sample into `out`.
    pub fn drain_into(&mut self, out: &mut Vec<f32>) {
        let n = self.rx.slots();
        if let Ok(chunk) = self.rx.read_chunk(n) {
            out.extend(chunk);
        }
    }
}

impl Drop for SystemAudioTap {
    fn drop(&mut self) {
        // SAFETY: tearing down the objects created in `start`, in reverse order.
        unsafe {
            AudioDeviceStop(self.aggregate, self.proc_id);
            AudioDeviceDestroyIOProcID(self.aggregate, self.proc_id);
            AudioHardwareDestroyAggregateDevice(self.aggregate);
            AudioHardwareDestroyProcessTap(self.tap);
        }
    }
}
