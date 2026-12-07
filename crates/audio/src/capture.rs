//! Microphone capture (CoreAudio through cpal) into a lock-free ring buffer, converted to
//! 16 kHz mono by [`Recorder`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};

use crate::level::rms;
use crate::resample::{ResampleError, Resampler, to_mono};

/// Ring buffer length in seconds of raw audio.
const RING_SECONDS: usize = 10;

/// Capture errors.
#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no microphone found")]
    NoDevice,
    #[error("microphone access denied")]
    PermissionDenied,
    #[error("microphone error: {0}")]
    Device(String),
    #[error("unsupported sample format {0}")]
    Format(String),
    #[error(transparent)]
    Resample(#[from] ResampleError),
}

impl CaptureError {
    /// The kind of error, without free text (it can hold a device name).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::NoDevice => "no microphone found",
            Self::PermissionDenied => "access denied",
            Self::Device(_) => "device error",
            Self::Format(_) => "unsupported format",
            Self::Resample(_) => "resampling error",
        }
    }
}

/// An input device the user can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDevice {
    /// Stable identifier (saved in settings).
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Lists the available microphones.
pub fn input_devices() -> Vec<InputDevice> {
    let host = cpal::default_host();
    let default_id = host
        .default_input_device()
        .and_then(|d| d.id().ok())
        .map(|i| i.to_string());
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| {
            let id = d.id().ok()?.to_string();
            let name = d
                .description()
                .ok()
                .map_or_else(|| id.clone(), |x| x.name().to_owned());
            Some(InputDevice {
                is_default: Some(&id) == default_id.as_ref(),
                id,
                name,
            })
        })
        .collect()
}

fn find_device(id: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(id) = id
        && let Ok(mut devices) = host.input_devices()
        && let Some(d) = devices.find(|d| d.id().ok().is_some_and(|i| i.to_string() == id))
    {
        return Some(d);
    }
    host.default_input_device()
}

fn map_err(e: impl std::fmt::Display) -> CaptureError {
    let text = e.to_string();
    if text.to_lowercase().contains("permission") {
        CaptureError::PermissionDenied
    } else {
        CaptureError::Device(text)
    }
}

/// A running microphone stream. Not `Send`: keep it on the thread that started it.
pub struct MicCapture {
    _stream: cpal::Stream,
    rx: rtrb::Consumer<f32>,
    sample_rate: u32,
    channels: u16,
    level: Arc<AtomicU32>,
    dropped: Arc<AtomicU64>,
    /// Set when macOS reports an error on the stream (microphone unplugged…).
    failed: Arc<AtomicBool>,
}

impl std::fmt::Debug for MicCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MicCapture")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .finish_non_exhaustive()
    }
}

/// Shared, cheap view of the current input level (0.0–1.0 RMS), for the pill.
#[derive(Debug, Clone)]
pub struct LevelMeter(Arc<AtomicU32>);

impl LevelMeter {
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

impl MicCapture {
    /// Opens the chosen microphone (or the default one) and starts capturing.
    pub fn start(device_id: Option<&str>) -> Result<Self, CaptureError> {
        let device = find_device(device_id).ok_or(CaptureError::NoDevice)?;
        let supported = device.default_input_config().map_err(map_err)?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.config();
        let sample_rate = config.sample_rate;
        let channels = config.channels;
        let capacity = sample_rate as usize * channels as usize * RING_SECONDS;
        let (mut tx, rx) = rtrb::RingBuffer::<f32>::new(capacity.max(1));
        let level = Arc::new(AtomicU32::new(0));
        let dropped = Arc::new(AtomicU64::new(0));
        let (lv, dr) = (level.clone(), dropped.clone());
        let mut push = move |samples: &mut dyn Iterator<Item = f32>, n: usize, rms_value: f32| {
            lv.store(rms_value.to_bits(), Ordering::Relaxed);
            let mut lost = 0u64;
            for s in samples {
                if tx.push(s).is_err() {
                    lost += 1;
                }
            }
            let _ = n;
            if lost > 0 {
                dr.fetch_add(lost, Ordering::Relaxed);
            }
        };
        let failed = Arc::new(AtomicBool::new(false));
        let on_error = {
            let failed = failed.clone();
            move |_e: cpal::Error| failed.store(true, Ordering::Relaxed)
        };
        let stream = match format {
            SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
                config,
                move |data: &[f32], _| push(&mut data.iter().copied(), data.len(), rms(data)),
                on_error,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
                config,
                move |data: &[i16], _| {
                    let level = rms_i16(data);
                    push(
                        &mut data.iter().map(|&s| f32::from(s) / 32768.0),
                        data.len(),
                        level,
                    )
                },
                on_error,
                None,
            ),
            other => return Err(CaptureError::Format(format!("{other:?}"))),
        }
        .map_err(map_err)?;
        stream.play().map_err(map_err)?;
        Ok(Self {
            _stream: stream,
            rx,
            sample_rate,
            channels,
            level,
            dropped,
            failed,
        })
    }

    /// Whether the stream reported an error (the microphone may be gone).
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Native sample rate of the device.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Number of interleaved channels.
    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// A handle to read the live level from another thread.
    pub fn level_meter(&self) -> LevelMeter {
        LevelMeter(self.level.clone())
    }

    /// Samples lost because the reader was too slow.
    pub fn dropped_samples(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Moves every captured interleaved sample into `out`.
    pub fn drain_into(&mut self, out: &mut Vec<f32>) {
        let n = self.rx.slots();
        if let Ok(chunk) = self.rx.read_chunk(n) {
            out.extend(chunk);
        }
    }
}

fn rms_i16(data: &[i16]) -> f32 {
    if data.is_empty() {
        return 0.0;
    }
    let sum: f32 = data.iter().map(|&s| (f32::from(s) / 32768.0).powi(2)).sum();
    (sum / data.len() as f32).sqrt()
}

/// Microphone capture converted to 16 kHz mono, accumulated in memory.
#[derive(Debug)]
pub struct Recorder {
    mic: MicCapture,
    resampler: Resampler,
    raw: Vec<f32>,
    out: Vec<f32>,
}

impl Recorder {
    /// Starts recording from the chosen microphone.
    pub fn start(device_id: Option<&str>) -> Result<Self, CaptureError> {
        let mic = MicCapture::start(device_id)?;
        let resampler = Resampler::new(mic.sample_rate())?;
        Ok(Self {
            mic,
            resampler,
            raw: Vec::new(),
            out: Vec::new(),
        })
    }

    /// Live level handle.
    pub fn level_meter(&self) -> LevelMeter {
        self.mic.level_meter()
    }

    /// Pulls pending audio and converts it; returns the newly converted 16 kHz samples.
    pub fn poll(&mut self) -> Result<&[f32], CaptureError> {
        self.raw.clear();
        self.mic.drain_into(&mut self.raw);
        let start = self.out.len();
        if !self.raw.is_empty() {
            let mono = to_mono(&self.raw, usize::from(self.mic.channels()));
            let converted = self.resampler.push(&mono)?;
            self.out.extend_from_slice(&converted);
        }
        Ok(&self.out[start..])
    }

    /// Like [`Recorder::poll`], but the new samples are handed over instead of kept: for long
    /// recordings (meetings) that store the sound elsewhere, so memory does not grow.
    pub fn drain(&mut self) -> Result<Vec<f32>, CaptureError> {
        self.poll()?;
        Ok(std::mem::take(&mut self.out))
    }

    /// Whether the microphone reported an error (unplugged, Bluetooth gone…).
    pub fn is_failed(&self) -> bool {
        self.mic.failed()
    }

    /// Copy of the last `max` samples recorded so far (live preview).
    pub fn tail(&self, max: usize) -> Vec<f32> {
        let start = self.out.len().saturating_sub(max);
        self.out[start..].to_vec()
    }

    /// Seconds recorded so far.
    pub fn seconds(&self) -> f32 {
        self.out.len() as f32 / crate::TARGET_RATE as f32
    }

    /// Stops and returns the whole recording at 16 kHz mono.
    pub fn finish(mut self) -> Result<Vec<f32>, CaptureError> {
        self.poll()?;
        let tail = self.resampler.flush()?;
        self.out.extend_from_slice(&tail);
        Ok(self.out)
    }
}
