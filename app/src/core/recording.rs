//! Keeping the audio of a meeting: a stereo 16 kHz WAV written while recording (left =
//! microphone, right = system audio), converted to AAC (M4A) when the meeting is over.
//!
//! The WAV grows on disk as the meeting goes; nothing but a few chunks is held in memory. It is
//! handed to macOS every [`FLUSH_EVERY`] with a correct header, and forced onto the disk every
//! [`SYNC_EVERY`]: an app killed on the spot loses about two seconds, a Mac that loses power
//! about ten. When no system audio is captured, the right channel is silence (and the last
//! second waits in memory, see [`MAX_LAG`]).

use std::fs::File;
use std::io::{BufWriter, Seek, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cv_domain::MeetingId;
use cv_storage::AppPaths;
use cv_storage::audio::RECORDING_STEM;
use cv_storage::diagnostic::log;

use super::Services;

const RATE: u32 = 16_000;
/// When one channel is this many frames ahead of the other, the late one is padded with
/// silence (a source that stalls or is absent must not make the other pile up in memory, and the
/// two channels stay aligned in time).
const MAX_LAG: usize = RATE as usize;

/// How often the recording is handed to macOS (survives the app being killed).
const FLUSH_EVERY: Duration = Duration::from_secs(1);
/// How often it is forced onto the disk (survives a power cut).
const SYNC_EVERY: Duration = Duration::from_secs(10);

/// Writes two mono streams arriving in chunks of different sizes as one stereo WAV.
pub struct StereoWriter<W: Write + Seek> {
    wav: hound::WavWriter<W>,
    left: Vec<f32>,
    right: Vec<f32>,
    /// Frames given to the left channel so far, silence added for alignment included.
    left_total: u64,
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
            left_total: 0,
        })
    }

    pub fn push_left(&mut self, samples: &[f32]) {
        self.left.extend_from_slice(samples);
        self.left_total += samples.len() as u64;
    }

    /// Adds silence to the left channel until it holds `frames` frames (a microphone that came
    /// back after a cut: what follows stays at the right time).
    pub fn pad_left_to(&mut self, frames: u64) {
        let missing = frames.saturating_sub(self.left_total);
        if missing > 0 {
            let missing = usize::try_from(missing).unwrap_or(usize::MAX);
            self.left
                .resize(self.left.len().saturating_add(missing), 0.0);
            self.left_total = frames;
        }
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
                self.left_total += (r - l) as u64;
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

    /// Hands everything written so far to macOS, with the header matching it.
    pub fn flush(&mut self) -> Result<(), hound::Error> {
        self.wav.flush()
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
    /// Same file, for the disk synchronisation (done on its own thread: it can take a while).
    file: Option<File>,
    syncing: Arc<AtomicBool>,
    flushed: Instant,
    synced: Instant,
}

impl MeetingRecorder {
    /// Opens `recording.wav` in the meeting's audio folder; `None` when it cannot be created.
    pub fn create(paths: &AppPaths, id: MeetingId) -> Option<Self> {
        let dir = paths.meeting_audio(id);
        std::fs::create_dir_all(&dir).ok()?;
        let file = File::create(dir.join(format!("{RECORDING_STEM}.wav"))).ok()?;
        let clone = file.try_clone().ok();
        let writer = StereoWriter::new(BufWriter::new(file)).ok()?;
        Some(Self {
            writer: Some(writer),
            file: clone,
            syncing: Arc::default(),
            flushed: Instant::now(),
            synced: Instant::now(),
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

    /// See [`StereoWriter::pad_left_to`].
    pub fn pad_left_to(&mut self, frames: u64) {
        if let Some(w) = self.writer.as_mut() {
            w.pad_left_to(frames);
        }
    }

    /// Flushes what both channels have to disk. Returns `true` when the recording has just
    /// stopped because the disk refused it (full disk…): the user must be told.
    pub fn flush_ready(&mut self) -> bool {
        let Some(w) = self.writer.as_mut() else {
            return false;
        };
        let mut ok = w.write_ready().is_ok();
        if ok && self.flushed.elapsed() >= FLUSH_EVERY {
            self.flushed = Instant::now();
            ok = w.flush().is_ok();
            self.sync();
        }
        if !ok {
            log("meeting", "the recording stopped: the disk refused it");
            self.writer = None;
        }
        !ok
    }

    fn sync(&mut self) {
        if self.synced.elapsed() < SYNC_EVERY || self.syncing.swap(true, Ordering::SeqCst) {
            return;
        }
        self.synced = Instant::now();
        let syncing = self.syncing.clone();
        let file = self.file.as_ref().and_then(|f| f.try_clone().ok());
        let spawned = std::thread::Builder::new()
            .name("vc-sync".into())
            .spawn(move || {
                if let Some(f) = file {
                    let _ = f.sync_data();
                }
                syncing.store(false, Ordering::SeqCst);
            });
        if spawned.is_err() {
            self.syncing.store(false, Ordering::SeqCst);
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
pub(crate) mod crash {
    //! A recording whose process is really killed (SIGKILL: nothing gets to clean up).
    use super::*;
    use std::path::Path;

    const ENV: &str = "VOICECRAFT_TEST_KILLED_RECORDING";
    const CHUNK: usize = 800; // 50 ms

    /// The process that gets killed: records `input.raw` (interleaved f32) at about three
    /// times real time, notes how far it got, then keeps recording silence until killed.
    #[test]
    #[ignore = "run by killed_recording"]
    fn recording_process() {
        let Some(root) = std::env::var_os(ENV) else {
            return;
        };
        let root = std::path::PathBuf::from(root);
        let bytes = std::fs::read(root.join("input.raw")).expect("input");
        let samples: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let mic_only = root.join("mic-only").exists();
        let mut rec = MeetingRecorder::create(&AppPaths::new(&root), MeetingId(1)).expect("rec");
        let mut done = 0;
        loop {
            let at = (done * 2).min(samples.len());
            let end = (at + CHUNK * 2).min(samples.len());
            let mut left: Vec<f32> = samples[at..end].iter().step_by(2).copied().collect();
            let mut right: Vec<f32> = samples[at..end]
                .iter()
                .skip(1)
                .step_by(2)
                .copied()
                .collect();
            left.resize(CHUNK, 0.0);
            right.resize(CHUNK, 0.0);
            rec.left(&left);
            if !mic_only {
                rec.right(&right);
            }
            rec.flush_ready();
            done += CHUNK;
            let tmp = root.join("progress.tmp");
            std::fs::write(&tmp, done.to_string()).expect("progress");
            std::fs::rename(&tmp, root.join("progress")).expect("progress");
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    /// Records in another process, kills it once `frames` frames were given to it, and returns
    /// how many it had received. The WAV is left in the folder of meeting 1 under `root`.
    pub fn killed_recording(
        root: &Path,
        left: &[f32],
        right: Option<&[f32]>,
        frames: usize,
    ) -> usize {
        let mut raw = Vec::with_capacity(left.len() * 8);
        for (i, l) in left.iter().enumerate() {
            raw.extend_from_slice(&l.to_le_bytes());
            let r = right.and_then(|r| r.get(i)).copied().unwrap_or(0.0);
            raw.extend_from_slice(&r.to_le_bytes());
        }
        std::fs::write(root.join("input.raw"), raw).expect("input");
        if right.is_none() {
            std::fs::write(root.join("mic-only"), b"").expect("flag");
        }
        let mut child = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "core::recording::crash::recording_process",
                "--exact",
                "--ignored",
            ])
            .env(ENV, root)
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("spawn");
        let received = || -> usize {
            std::fs::read_to_string(root.join("progress"))
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
        };
        let started = Instant::now();
        while received() < frames && started.elapsed() < Duration::from_secs(120) {
            std::thread::sleep(Duration::from_millis(5));
        }
        child.kill().expect("kill");
        child.wait().expect("wait");
        let got = received();
        assert!(got >= frames, "the recording process did not run");
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_killed_recording_loses_at_most_a_few_seconds() {
        for mic_only in [true, false] {
            let tmp = tempfile::tempdir().expect("tmp");
            let left: Vec<f32> = (0..16_000 * 20).map(|i| (i % 100) as f32 / 200.0).collect();
            let right = (!mic_only).then_some(left.as_slice());
            // About 10 s of sound received, killed at an arbitrary moment.
            let got = crash::killed_recording(tmp.path(), &left, right, 16_000 * 10 + 700);
            let wav = AppPaths::new(tmp.path())
                .meeting_audio(MeetingId(1))
                .join("recording.wav");
            assert!(crate::core::retranscribe::repair_wav(&wav));
            let kept = hound::WavReader::open(&wav).expect("wav").duration() as usize;
            let lost = (got - kept) as f32 / RATE as f32;
            eprintln!("mic only {mic_only}: received {got}, kept {kept}, lost {lost:.2} s");
            // The process runs about 3 times faster than real time: one flush period of one
            // second there is about 3 s of sound, plus the second that waits for the other side.
            assert!(lost < 5.0, "lost {lost} s");
        }
    }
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
    fn a_microphone_back_after_a_cut_stays_on_time() {
        let bytes = written(|w| {
            w.push_left(&[0.5; 10]);
            w.push_right(&[0.5; 10]);
            w.write_ready().expect("write");
            // The microphone is gone while the other side goes on, then comes back at 30.
            w.push_right(&[0.25; 20]);
            w.pad_left_to(30);
            w.push_left(&[0.5; 5]);
            w.push_right(&[0.25; 5]);
        });
        let (_, f) = frames(bytes);
        assert_eq!(f.len(), 35);
        assert!(f[10..30].iter().all(|(l, _)| *l == 0));
        assert!(f[30..].iter().all(|(l, _)| *l != 0));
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
