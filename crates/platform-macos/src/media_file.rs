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

fn audio_settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    // The AVAudioSettings constants are NSStrings equal to their own names.
    let format_id = NSNumber::new_u32(objc2_core_audio_types::kAudioFormatLinearPCM);
    let rate = NSNumber::new_u32(TARGET_RATE);
    let channels = NSNumber::new_u32(1);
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
    let duration = duration_secs(path)?;
    let expected = duration.map(|d| d * f64::from(TARGET_RATE));
    let mut out: Vec<f32> = Vec::with_capacity(expected.map_or(0, |e| e as usize));

    let (reader, output) = autoreleasepool(|_| -> Result<_, MediaError> {
        let asset = open_asset(path)?;
        let tracks = audio_tracks(&asset)?;
        // SAFETY: the asset is a valid AVAsset.
        let reader = unsafe { AVAssetReader::assetReaderWithAsset_error(&asset) }
            .map_err(|e| MediaError::Decode(e.localizedDescription().to_string()))?;
        let settings = audio_settings();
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
            let start = out.len();
            out.resize(start + count, 0.0);
            let dest = NonNull::from(&mut out[start]).cast::<c_void>();
            // SAFETY: `dest` points to `count * 4` writable bytes (just allocated).
            let status = unsafe { block.copy_data_bytes(0, count * size_of::<f32>(), dest) };
            if status != 0 {
                return Err(MediaError::Decode(format!(
                    "CoreMedia error {status} while copying audio"
                )));
            }
            Ok(true)
        })?;
        if let Some(e) = expected.filter(|e| *e > 0.0) {
            on_progress(((out.len() as f64 / e) as f32).clamp(0.0, 1.0));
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
    Ok(out)
}

fn reader_error(reader: &AVAssetReader) -> String {
    // SAFETY: plain message send.
    unsafe { reader.error() }.map_or_else(
        || "unknown error".to_owned(),
        |e| e.localizedDescription().to_string(),
    )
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
}
