//! Decoding of audio and video files through AVFoundation: duration and 16 kHz mono f32 samples.
//!
//! Tracks are loaded with the synchronous `tracksWithMediaType:` (deprecated by Apple in favour
//! of a completion handler). It blocks until the tracks are known, which is exactly what a
//! background worker wants, and avoids a callback/channel dance. It works from any thread.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderAudioMixOutput, AVAssetReaderOutput, AVAssetReaderStatus,
    AVAssetTrack, AVMediaTypeAudio, AVURLAsset,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};

/// Output sample rate of [`decode_to_16k_mono`].
const TARGET_RATE: u32 = 16_000;

/// Errors from media decoding.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("cannot open the file")]
    Open,
    #[error("the file has no audio track")]
    NoAudio,
    #[error("decoding failed: {0}")]
    Decode(String),
    #[error("cancelled")]
    Cancelled,
}

impl MediaError {
    /// The kind of error, without the system's message (it can hold a file name).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Open => "cannot open",
            Self::NoAudio => "no audio track",
            Self::Decode(_) => "decoding failed",
            Self::Cancelled => "cancelled",
        }
    }
}

fn open_asset(path: &Path) -> Result<Retained<AVURLAsset>, MediaError> {
    let path_str = path.to_str().ok_or(MediaError::Open)?;
    if !path.is_file() {
        return Err(MediaError::Open);
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(path_str));
    // SAFETY: `url` is a valid file URL; a nil options dictionary is allowed.
    Ok(unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) })
}

#[allow(deprecated)]
fn audio_tracks(asset: &AVURLAsset) -> Result<Retained<NSArray<AVAssetTrack>>, MediaError> {
    // SAFETY: `AVMediaTypeAudio` is a valid constant; the call blocks until tracks are loaded.
    let media_type = unsafe { AVMediaTypeAudio }.ok_or(MediaError::NoAudio)?;
    // SAFETY: plain message send on a valid asset.
    let tracks = unsafe { asset.tracksWithMediaType(media_type) };
    if tracks.is_empty() {
        Err(MediaError::NoAudio)
    } else {
        Ok(tracks)
    }
}

fn seconds_of(time: objc2_core_media::CMTime) -> Option<f64> {
    // SAFETY: pure function on a plain value.
    let s = unsafe { time.seconds() };
    (s.is_finite() && s >= 0.0).then_some(s)
}

/// Duration of the audio of a media file, in seconds (None if unknown).
pub fn duration_secs(path: &Path) -> Result<Option<f64>, MediaError> {
    autoreleasepool(|_| {
        let asset = open_asset(path)?;
        let tracks = audio_tracks(&asset)?;
        // SAFETY: plain message send; blocks until the duration is loaded.
        #[allow(deprecated)]
        let asset_duration = seconds_of(unsafe { asset.duration() });
        if asset_duration.is_some() {
            return Ok(asset_duration);
        }
        // Fall back to the longest audio track.
        let mut best: Option<f64> = None;
        for track in tracks.iter() {
            // SAFETY: plain message send on a valid track.
            #[allow(deprecated)]
            let range = unsafe { track.timeRange() };
            if let Some(d) = seconds_of(range.duration) {
                best = Some(best.map_or(d, |b| b.max(d)));
            }
        }
        Ok(best)
    })
}

fn audio_settings(channels: u32) -> Retained<NSDictionary<NSString, AnyObject>> {
    // The AVAudioSettings constants are NSStrings equal to their own names.
    let format_id = NSNumber::new_u32(objc2_core_audio_types::kAudioFormatLinearPCM);
    let rate = NSNumber::new_u32(TARGET_RATE);
    let channels = NSNumber::new_u32(channels);
    let bits = NSNumber::new_u32(32);
    let yes = NSNumber::new_bool(true);
    let no = NSNumber::new_bool(false);
    let keys = [
        NSString::from_str("AVFormatIDKey"),
        NSString::from_str("AVSampleRateKey"),
        NSString::from_str("AVNumberOfChannelsKey"),
        NSString::from_str("AVLinearPCMBitDepthKey"),
        NSString::from_str("AVLinearPCMIsFloatKey"),
        NSString::from_str("AVLinearPCMIsBigEndianKey"),
        NSString::from_str("AVLinearPCMIsNonInterleaved"),
    ];
    let values: [&AnyObject; 7] = [&format_id, &rate, &channels, &bits, &yes, &no, &no]
        .map(|n: &Retained<NSNumber>| -> &AnyObject { n });
    let key_refs: [&NSString; 7] = std::array::from_fn(|i| &*keys[i]);
    NSDictionary::from_slices(&key_refs, &values)
}

/// Decodes the audio of any audio or video file AVFoundation can read into 16 kHz mono f32.
///
/// `on_progress(fraction 0..1)` is called regularly; `cancel` stops early with
/// [`MediaError::Cancelled`].
pub fn decode_to_16k_mono(
    path: &Path,
    on_progress: &mut dyn FnMut(f32),
    cancel: &AtomicBool,
) -> Result<Vec<f32>, MediaError> {
    decode_to_16k(path, 1, on_progress, cancel)
}

/// Decodes a stereo file (a meeting recording: microphone left, system audio right) into two
/// 16 kHz channels. A mono file gives the same samples on both sides.
pub fn decode_to_16k_stereo(
    path: &Path,
    on_progress: &mut dyn FnMut(f32),
    cancel: &AtomicBool,
) -> Result<(Vec<f32>, Vec<f32>), MediaError> {
    let interleaved = decode_to_16k(path, 2, on_progress, cancel)?;
    let left = interleaved.iter().step_by(2).copied().collect();
    let right = interleaved.iter().skip(1).step_by(2).copied().collect();
    Ok((left, right))
}

/// Decodes to 16 kHz f32 with `channels` interleaved channels (1 or 2).
fn decode_to_16k(
    path: &Path,
    channels: u32,
    on_progress: &mut dyn FnMut(f32),
    cancel: &AtomicBool,
) -> Result<Vec<f32>, MediaError> {
    let expected = duration_secs(path)?.map(|d| d * f64::from(TARGET_RATE) * f64::from(channels));
    let mut out: Vec<f32> = Vec::with_capacity(expected.map_or(0, |e| e as usize));
    decode_16k_chunks(
        path,
        channels,
        &mut |chunk| out.extend_from_slice(chunk),
        on_progress,
        cancel,
    )?;
    Ok(out)
}

/// Decodes to 16 kHz f32 (`channels` interleaved, 1 or 2) and hands the audio to `on_chunk`
/// piece by piece, so a long recording never has to fit in memory at once. `on_chunk` may take
/// its time (decoding simply waits).
pub fn decode_16k_chunks(
    path: &Path,
    channels: u32,
    on_chunk: &mut dyn FnMut(&[f32]),
    on_progress: &mut dyn FnMut(f32),
    cancel: &AtomicBool,
) -> Result<(), MediaError> {
    let duration = duration_secs(path)?;
    let expected = duration.map(|d| d * f64::from(TARGET_RATE) * f64::from(channels));
    let mut buf: Vec<f32> = Vec::new();
    let mut total: usize = 0;

    let (reader, output) = autoreleasepool(|_| -> Result<_, MediaError> {
        let asset = open_asset(path)?;
        let tracks = audio_tracks(&asset)?;
        // SAFETY: the asset is a valid AVAsset.
        let reader = unsafe { AVAssetReader::assetReaderWithAsset_error(&asset) }
            .map_err(|e| MediaError::Decode(e.localizedDescription().to_string()))?;
        let settings = audio_settings(channels);
        // SAFETY: tracks come from this asset and are audio; settings are linear PCM keys.
        let output = unsafe {
            AVAssetReaderAudioMixOutput::assetReaderAudioMixOutputWithAudioTracks_audioSettings(
                &tracks,
                Some(&settings),
            )
        };
        // SAFETY: plain message sends on valid objects.
        unsafe {
            let base: &AVAssetReaderOutput = &output;
            if !reader.canAddOutput(base) {
                return Err(MediaError::Decode("unsupported audio format".into()));
            }
            reader.addOutput(base);
            if !reader.startReading() {
                return Err(MediaError::Decode(reader_error(&reader)));
            }
        }
        Ok((reader, output))
    })?;

    loop {
        if cancel.load(Ordering::Relaxed) {
            // SAFETY: plain message send.
            unsafe { reader.cancelReading() };
            return Err(MediaError::Cancelled);
        }
        let more = autoreleasepool(|_| -> Result<bool, MediaError> {
            let base: &AVAssetReaderOutput = &output;
            // SAFETY: plain message send on a started reader's output.
            let Some(sample) = (unsafe { base.copyNextSampleBuffer() }) else {
                return Ok(false);
            };
            // SAFETY: sample buffer is valid and retained for this scope.
            let Some(block) = (unsafe { sample.data_buffer() }) else {
                return Ok(true);
            };
            // SAFETY: plain query on a valid block buffer.
            let bytes = unsafe { block.data_length() };
            let count = bytes / size_of::<f32>();
            if count == 0 {
                return Ok(true);
            }
            buf.clear();
            buf.resize(count, 0.0);
            let dest = NonNull::from(&mut buf[0]).cast::<c_void>();
            // SAFETY: `dest` points to `count * 4` writable bytes (just allocated).
            let status = unsafe { block.copy_data_bytes(0, count * size_of::<f32>(), dest) };
            if status != 0 {
                return Err(MediaError::Decode(format!(
                    "CoreMedia error {status} while copying audio"
                )));
            }
            total += count;
            Ok(true)
        })?;
        if !buf.is_empty() {
            on_chunk(&buf);
            buf.clear();
        }
        if let Some(e) = expected.filter(|e| *e > 0.0) {
            on_progress(((total as f64 / e) as f32).clamp(0.0, 1.0));
        }
        if !more {
            break;
        }
    }

    // SAFETY: plain message send.
    let status = unsafe { reader.status() };
    if status == AVAssetReaderStatus::Failed {
        return Err(MediaError::Decode(reader_error(&reader)));
    }
    on_progress(1.0);
    Ok(())
}

fn reader_error(reader: &AVAssetReader) -> String {
    // SAFETY: plain message send.
    unsafe { reader.error() }.map_or_else(
        || "unknown error".to_owned(),
        |e| e.localizedDescription().to_string(),
    )
}

/// Frames moved per read/write step of [`encode_aac`].
const ENCODE_CHUNK: u32 = 32_768;
/// Bit rate of the AAC meeting recordings.
const AAC_BIT_RATE: u32 = 64_000;

/// Converts an audio file (the meeting WAV) to AAC in an M4A container at about 64 kbps,
/// keeping its sample rate and channel count. Reads and writes with `AVAudioFile`, which works
/// from any thread. On error the destination file is removed.
pub fn encode_aac(src: &Path, dst: &Path) -> Result<(), MediaError> {
    let result = autoreleasepool(|_| encode_aac_inner(src, dst));
    if result.is_err() {
        let _ = std::fs::remove_file(dst);
    }
    result
}

fn file_url(path: &Path) -> Result<Retained<NSURL>, MediaError> {
    let s = path.to_str().ok_or(MediaError::Open)?;
    Ok(NSURL::fileURLWithPath(&NSString::from_str(s)))
}

fn encode_aac_inner(src: &Path, dst: &Path) -> Result<(), MediaError> {
    use objc2::AnyThread;
    use objc2_avf_audio::{AVAudioFile, AVAudioPCMBuffer};

    if !src.is_file() {
        return Err(MediaError::Open);
    }
    let err = |e: Retained<objc2_foundation::NSError>| {
        MediaError::Decode(e.localizedDescription().to_string())
    };
    let src_url = file_url(src)?;
    let dst_url = file_url(dst)?;
    // SAFETY: valid file URL; the error is returned, not thrown.
    let input = unsafe { AVAudioFile::initForReading_error(AVAudioFile::alloc(), &src_url) }
        .map_err(err)?;
    // SAFETY: plain queries on an open file.
    let format = unsafe { input.processingFormat() };
    // SAFETY: plain queries on a valid format.
    let (rate, channels) = unsafe { (format.sampleRate(), format.channelCount()) };

    let keys = [
        NSString::from_str("AVFormatIDKey"),
        NSString::from_str("AVSampleRateKey"),
        NSString::from_str("AVNumberOfChannelsKey"),
        NSString::from_str("AVEncoderBitRateKey"),
    ];
    let aac = NSNumber::new_u32(objc2_core_audio_types::kAudioFormatMPEG4AAC);
    let rate_n = NSNumber::new_f64(rate);
    let channels_n = NSNumber::new_u32(channels);
    let bits_n = NSNumber::new_u32(AAC_BIT_RATE * channels.max(1) / 2);
    let values: [&AnyObject; 4] =
        [&aac, &rate_n, &channels_n, &bits_n].map(|n: &Retained<NSNumber>| -> &AnyObject { n });
    let key_refs: [&NSString; 4] = std::array::from_fn(|i| &*keys[i]);
    let settings: Retained<NSDictionary<NSString, AnyObject>> =
        NSDictionary::from_slices(&key_refs, &values);
    // SAFETY: valid URL and AAC settings; the error is returned.
    let output = unsafe {
        AVAudioFile::initForWriting_settings_error(AVAudioFile::alloc(), &dst_url, &settings)
    }
    .map_err(err)?;

    // SAFETY: `format` is the file's own processing format.
    let buffer = unsafe {
        AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
            AVAudioPCMBuffer::alloc(),
            &format,
            ENCODE_CHUNK,
        )
    }
    .ok_or_else(|| MediaError::Decode("cannot allocate an audio buffer".into()))?;
    // SAFETY: plain query on an open file.
    let total = unsafe { input.length() };
    // Reading at the very end is an error (end of file), so stop on the frame count instead.
    // SAFETY (all three calls): the buffer matches the file's processing format, which the
    // output accepts too (same rate and channels); errors are returned.
    while unsafe { input.framePosition() } < total {
        unsafe { input.readIntoBuffer_frameCount_error(&buffer, ENCODE_CHUNK) }.map_err(err)?;
        if unsafe { buffer.frameLength() } == 0 {
            break;
        }
        unsafe { output.writeFromBuffer_error(&buffer) }.map_err(err)?;
    }
    // SAFETY: closing finalises the M4A container.
    unsafe { output.close() };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_open_error() {
        let p = Path::new("/nonexistent/vc_missing.wav");
        assert!(matches!(duration_secs(p), Err(MediaError::Open)));
        let cancel = AtomicBool::new(false);
        assert!(matches!(
            decode_to_16k_mono(p, &mut |_| {}, &cancel),
            Err(MediaError::Open)
        ));
    }

    #[test]
    fn non_media_file_is_not_a_crash() {
        let p = std::env::temp_dir().join("vc_media_file_test.txt");
        std::fs::write(&p, b"not media").unwrap_or_default();
        assert!(duration_secs(&p).is_err());
        let _ = std::fs::remove_file(&p);
    }

    /// Minimal 16-bit PCM WAV (RIFF header written by hand; this crate has no WAV library).
    fn wav_bytes(rate: u32, channels: u16, frames: &[(i16, i16)]) -> Vec<u8> {
        let data_len = (frames.len() * usize::from(channels) * 2) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data_len).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
        v.extend_from_slice(&(channels * 2).to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_len.to_le_bytes());
        for (l, r) in frames {
            v.extend_from_slice(&l.to_le_bytes());
            if channels == 2 {
                v.extend_from_slice(&r.to_le_bytes());
            }
        }
        v
    }

    #[test]
    fn stereo_wav_becomes_a_smaller_m4a_of_the_same_length() {
        let dir = tempdir_for_test("aac");
        let frames: Vec<(i16, i16)> = (0..16_000 * 3)
            .map(|i| {
                let t = f64::from(i) / 16_000.0;
                let a = ((t * 440.0 * std::f64::consts::TAU).sin() * 8000.0) as i16;
                let b = ((t * 660.0 * std::f64::consts::TAU).sin() * 8000.0) as i16;
                (a, b)
            })
            .collect();
        let wav = dir.join("a.wav");
        let m4a = dir.join("a.m4a");
        std::fs::write(&wav, wav_bytes(16_000, 2, &frames)).expect("write wav");
        encode_aac(&wav, &m4a).expect("encode");
        let (w, m) = (
            std::fs::metadata(&wav).expect("wav").len(),
            std::fs::metadata(&m4a).expect("m4a").len(),
        );
        assert!(m > 1_000 && m * 4 < w, "wav {w} bytes, m4a {m} bytes");
        let d = duration_secs(&m4a).expect("duration").expect("known");
        assert!((d - 3.0).abs() < 0.2, "duration {d}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stereo_decoding_keeps_the_two_sides_apart_even_after_compression() {
        let dir = tempdir_for_test("stereo");
        // Left: a tone during the first second only; right: a tone during the last second.
        let frames: Vec<(i16, i16)> = (0..16_000 * 3)
            .map(|i| {
                let t = f64::from(i) / 16_000.0;
                let s = ((t * 440.0 * std::f64::consts::TAU).sin() * 8000.0) as i16;
                (if t < 1.0 { s } else { 0 }, if t >= 2.0 { s } else { 0 })
            })
            .collect();
        let wav = dir.join("s.wav");
        let m4a = dir.join("s.m4a");
        std::fs::write(&wav, wav_bytes(16_000, 2, &frames)).expect("write wav");
        encode_aac(&wav, &m4a).expect("encode");
        let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
        for file in [&wav, &m4a] {
            let (left, right) =
                decode_to_16k_stereo(file, &mut |_| {}, &AtomicBool::new(false)).expect("decode");
            assert!((left.len() as i64 - 48_000).abs() < 4_000, "{}", left.len());
            assert_eq!(left.len(), right.len());
            let (l1, l3) = (energy(&left[2_000..14_000]), energy(&left[34_000..46_000]));
            let (r1, r3) = (
                energy(&right[2_000..14_000]),
                energy(&right[34_000..46_000]),
            );
            assert!(l1 > 100.0 * l3.max(1e-9), "left {l1} {l3}");
            assert!(r3 > 100.0 * r1.max(1e-9), "right {r1} {r3}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encoding_a_missing_or_broken_file_fails_and_leaves_nothing() {
        let dir = tempdir_for_test("aac-bad");
        let m4a = dir.join("x.m4a");
        assert!(matches!(
            encode_aac(&dir.join("missing.wav"), &m4a),
            Err(MediaError::Open)
        ));
        let bad = dir.join("bad.wav");
        std::fs::write(&bad, b"not a wav").expect("write");
        assert!(encode_aac(&bad, &m4a).is_err());
        assert!(!m4a.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tempdir_for_test(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vc_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    /// Manual check with a real recording: `VC_AAC_SRC=in.wav VC_AAC_DST=out.m4a cargo test`.
    #[test]
    fn encodes_the_file_named_by_the_environment() {
        let (Some(src), Some(dst)) = (
            std::env::var_os("VC_AAC_SRC"),
            std::env::var_os("VC_AAC_DST"),
        ) else {
            return;
        };
        encode_aac(Path::new(&src), Path::new(&dst)).expect("encode");
    }
}
