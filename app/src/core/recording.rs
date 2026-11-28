//! Keeping the audio of a meeting: a stereo 16 kHz WAV written while recording (left =
//! microphone, right = system audio), converted to AAC (M4A) when the meeting is over.
//!
//! The WAV grows on disk as the meeting goes; nothing but a few chunks is held in memory. The
//! header is only completed by `finish`: if the app crashes mid-meeting, the leftover WAV has an
//! incorrect length in its header (most players still cope, some do not). When no system audio
//! is captured, the right channel is silence.

use std::fs::File;
use std::io::{BufWriter, Seek, Write};

use cv_domain::MeetingId;
use cv_storage::AppPaths;
use cv_storage::audio::RECORDING_STEM;

use super::Services;

const RATE: u32 = 16_000;
/// When one channel is this many frames ahead of the other, the late one is padded with
/// silence (a source that stalls or is absent must not make the other pile up in memory, and the
/// two channels stay aligned in time).
const MAX_LAG: usize = RATE as usize;

/// Writes two mono streams arriving in chunks of different sizes as one stereo WAV.
pub struct StereoWriter<W: Write + Seek> {
    wav: hound::WavWriter<W>,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl<W: Write + Seek> StereoWriter<W> {
    pub fn new(out: W) -> Result<Self, hound::Error> {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        Ok(Self {
            wav: hound::WavWriter::new(out, spec)?,
            left: Vec::new(),
            right: Vec::new(),
        })
    }

    pub fn push_left(&mut self, samples: &[f32]) {
        self.left.extend_from_slice(samples);
    }

    pub fn push_right(&mut self, samples: &[f32]) {
        self.right.extend_from_slice(samples);
    }

    /// Writes the frames both channels have; pads the channel that lags by more than
    /// [`MAX_LAG`] frames.
    pub fn write_ready(&mut self) -> Result<(), hound::Error> {
        let (l, r) = (self.left.len(), self.right.len());
        if l.abs_diff(r) > MAX_LAG {
            if l > r {
                self.right.resize(l, 0.0);
            } else {
                self.left.resize(r, 0.0);
            }
        }
        self.write_common()
    }

    fn write_common(&mut self) -> Result<(), hound::Error> {
        let n = self.left.len().min(self.right.len());
        for (l, r) in self.left[..n].iter().zip(&self.right[..n]) {
            self.wav.write_sample(to_i16(*l))?;
            self.wav.write_sample(to_i16(*r))?;
        }
        self.left.drain(..n);
        self.right.drain(..n);
        Ok(())
    }

    /// Writes what is left (the shorter channel padded with silence) and completes the header.
    pub fn finish(mut self) -> Result<(), hound::Error> {
        let n = self.left.len().max(self.right.len());
        self.left.resize(n, 0.0);
        self.right.resize(n, 0.0);
        self.write_common()?;
        self.wav.finalize()
    }
}

fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
}

/// The recorder held by a meeting; any write error switches it off (the meeting goes on).
pub struct MeetingRecorder {
    writer: Option<StereoWriter<BufWriter<File>>>,
}

impl MeetingRecorder {
    /// Opens `recording.wav` in the meeting's audio folder; `None` when it cannot be created.
    pub fn create(paths: &AppPaths, id: MeetingId) -> Option<Self> {
        let dir = paths.meeting_audio(id);
        std::fs::create_dir_all(&dir).ok()?;
        let file = File::create(dir.join(format!("{RECORDING_STEM}.wav"))).ok()?;
        let writer = StereoWriter::new(BufWriter::new(file)).ok()?;
        Some(Self {
            writer: Some(writer),
        })
    }

    pub fn left(&mut self, samples: &[f32]) {
        if let Some(w) = self.writer.as_mut() {
            w.push_left(samples);
        }
    }

    pub fn right(&mut self, samples: &[f32]) {
        if let Some(w) = self.writer.as_mut() {
            w.push_right(samples);
        }
    }

    /// Flushes what both channels have to disk.
    pub fn flush_ready(&mut self) {
        if let Some(w) = self.writer.as_mut()
            && w.write_ready().is_err()
        {
            self.writer = None;
        }
    }

    pub fn finish(mut self) -> bool {
        self.writer.take().is_some_and(|w| w.finish().is_ok())
    }
}

/// Converts `recording.wav` to `recording.m4a` and removes the WAV; on failure the WAV stays.
pub fn compress(paths: &AppPaths, id: MeetingId) -> bool {
    let dir = paths.meeting_audio(id);
    let wav = dir.join(format!("{RECORDING_STEM}.wav"));
    if !wav.is_file() {
        return false;
    }
    // Written under another name first: a half-written file must never be offered.
    let tmp = dir.join(format!("{RECORDING_STEM}.tmp.m4a"));
    let done = dir.join(format!("{RECORDING_STEM}.m4a"));
    let converted = cv_platform_macos::media_file::encode_aac(&wav, &tmp).is_ok()
        && std::fs::rename(&tmp, &done).is_ok();
    if converted {
        let _ = std::fs::remove_file(&wav);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
    converted
}

/// Deletes the recordings older than the retention setting. Returns whether any went.
pub fn prune(sv: &Services) -> bool {
    let Some(days) = sv.settings().meetings.audio_retention_days else {
        return false;
    };
    prune_with(&sv.paths, days)
}

fn prune_with(paths: &AppPaths, days: u32) -> bool {
    !cv_storage::audio::prune_audio_older_than(paths, days).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::path::Path;

    /// Whether a path is a WAV (used to tell a raw recording from a compressed one).
    fn is_wav(path: &Path) -> bool {
        path.extension().is_some_and(|e| e == "wav")
    }

    fn frames(bytes: Vec<u8>) -> (hound::WavSpec, Vec<(i16, i16)>) {
        let mut reader = hound::WavReader::new(Cursor::new(bytes)).expect("read wav");
        let spec = reader.spec();
        let samples: Vec<i16> = reader
            .samples::<i16>()
            .map(|s| s.expect("sample"))
            .collect();
        (spec, samples.chunks(2).map(|c| (c[0], c[1])).collect())
    }

    fn written(f: impl FnOnce(&mut StereoWriter<&mut Cursor<Vec<u8>>>)) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut w = StereoWriter::new(&mut cursor).expect("writer");
            f(&mut w);
            w.finish().expect("finish");
        }
        cursor.into_inner()
    }

    #[test]
    fn interleaves_unequal_chunks_and_pads_the_shorter_channel() {
        let bytes = written(|w| {
            w.push_left(&[0.5, 0.5, 0.5]);
            w.push_right(&[-0.5]);
            w.write_ready().expect("write");
            w.push_right(&[-0.5, -0.5]);
            w.push_left(&[0.25, 0.25]);
            w.write_ready().expect("write");
            // 5 left samples, 3 right ones: the end pads the right channel.
        });
        let (spec, f) = frames(bytes);
        assert_eq!(
            (spec.channels, spec.sample_rate, spec.bits_per_sample),
            (2, 16_000, 16)
        );
        let half = (0.5 * f32::from(i16::MAX)).round() as i16;
        let quarter = (0.25 * f32::from(i16::MAX)).round() as i16;
        assert_eq!(
            f,
            vec![
                (half, -half),
                (half, -half),
                (half, -half),
                (quarter, 0),
                (quarter, 0)
            ]
        );
    }

    #[test]
    fn absent_channel_is_silence_and_memory_stays_bounded() {
        let bytes = written(|w| {
            for _ in 0..5 {
                w.push_left(&vec![0.1; MAX_LAG]);
                w.write_ready().expect("write");
            }
            // Only the part within MAX_LAG of the end can still be waiting.
            assert!(w.left.len() <= MAX_LAG && w.right.len() <= MAX_LAG);
        });
        let (_, f) = frames(bytes);
        assert_eq!(f.len(), 5 * MAX_LAG);
        assert!(f.iter().all(|(l, r)| *l != 0 && *r == 0));
    }

    #[test]
    fn clips_out_of_range_samples() {
        let bytes = written(|w| {
            w.push_left(&[2.0, -2.0]);
            w.push_right(&[0.0, 0.0]);
        });
        let (_, f) = frames(bytes);
        assert_eq!(f, vec![(i16::MAX, 0), (-i16::MAX, 0)]);
    }

    #[test]
    fn recorder_writes_a_wav_file_and_compress_without_wav_does_nothing() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let id = MeetingId(3);
        assert!(!compress(&paths, id));
        let mut rec = MeetingRecorder::create(&paths, id).expect("create");
        rec.left(&[0.1; 100]);
        rec.right(&[0.2; 60]);
        rec.flush_ready();
        assert!(rec.finish());
        let wav = paths.meeting_audio(id).join("recording.wav");
        assert!(is_wav(&wav));
        let (_, f) = frames(std::fs::read(&wav).expect("read"));
        assert_eq!(f.len(), 100);
    }

    #[test]
    fn compress_makes_a_small_m4a_and_removes_the_wav() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let id = MeetingId(4);
        let mut rec = MeetingRecorder::create(&paths, id).expect("create");
        let tone: Vec<f32> = (0..32_000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        rec.left(&tone);
        rec.right(&tone);
        rec.flush_ready();
        assert!(rec.finish());
        let wav_len = std::fs::metadata(paths.meeting_audio(id).join("recording.wav"))
            .expect("wav")
            .len();
        assert!(compress(&paths, id));
        let file = cv_storage::audio::audio_file(&paths, id).expect("file");
        assert!(!is_wav(&file));
        assert!(std::fs::metadata(&file).expect("m4a").len() * 3 < wav_len);
        assert!(!paths.meeting_audio(id).join("recording.wav").exists());
        assert!(!paths.meeting_audio(id).join("recording.tmp.m4a").exists());
    }

    #[test]
    fn failed_conversion_keeps_the_wav() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let id = MeetingId(5);
        let dir = paths.meeting_audio(id);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("recording.wav"), b"garbage").expect("write");
        assert!(!compress(&paths, id));
        assert!(dir.join("recording.wav").is_file());
        assert!(!dir.join("recording.tmp.m4a").exists());
    }

    #[test]
    fn retention_prune_reports_whether_something_went() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let dir = paths.meeting_audio(MeetingId(1));
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("recording.m4a"), b"x").expect("write");
        assert!(!prune_with(&paths, 7));
        assert!(dir.join("recording.m4a").exists());
    }
}
