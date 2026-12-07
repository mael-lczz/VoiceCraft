//! Transcribing a meeting again from its kept recording, and finishing the meetings the app
//! could not finish (crash, quit or Mac turned off during a recording).
//!
//! The recording is a stereo 16 kHz file (left = microphone, right = system audio). It is
//! decoded piece by piece and each channel is cut at pauses like a live meeting; at most a few
//! parts wait for the speech engine at a time, so a long meeting never sits in memory. The new
//! lines replace the old ones in one go, only once everything is transcribed.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::thread;

use crossbeam_channel::Receiver;
use cv_audio::level::{is_speech_with, threshold_for};
use cv_audio::segment::{LiveSegment, LiveSegmenter};
use cv_domain::app::Retranscription;
use cv_domain::{ActivityKind, MeetingId};
use cv_storage::diagnostic::log;
use cv_storage::{Meeting, MeetingStatus, NewSegment, Segment, SegmentSource};
use cv_transcription::tokenizer::join_words;

use super::engine::{Priority, TranscribeResult};
use super::speakers::{self, Heard, SpeakerWorker, Spoken, Who};
use super::tidy::Tidy;
use super::{Services, echo, recording};

const RATE: u64 = 16_000;
/// Parts handed to the speech engine before waiting for the oldest one.
const IN_FLIGHT: usize = 6;

/// Starts transcribing `id` again in the background (the user asked for it).
pub fn start(sv: &Services, id: MeetingId) {
    if sv.state.get().retranscription.is_some() {
        return;
    }
    // Shown at once, before the thread gets going (no second click in between).
    set_progress(sv, id, 0.0, false);
    let sv2 = sv.clone();
    let spawned = thread::Builder::new()
        .name("cv-retranscribe".into())
        .spawn(move || {
            let sv = sv2;
            let _busy = sv.activity.begin(ActivityKind::Transcribing);
            let _awake = cv_platform_macos::power::KeepAwake::new("VoiceCraft: transcribing");
            let ok = retranscribe(&sv, id, false);
            log(
                "retranscribe",
                &format!("meeting {} {}", id.0, if ok { "done" } else { "failed" }),
            );
            sv.set_state(|s| {
                s.retranscription = None;
                if !ok {
                    s.retranscription_failed = Some(id);
                }
            });
            sv.data_changed();
        });
    if spawned.is_err() {
        sv.set_state(|s| s.retranscription = None);
    }
}

/// Finishes the meetings a previous run left recording or transcribing: `ids`, listed at
/// startup before any meeting could start (a meeting recording now is never touched). Runs on
/// the calling thread.
pub fn recover_unfinished(sv: &Services, ids: &[MeetingId]) {
    let Ok(meetings) = sv.storage.unfinished_meetings() else {
        return;
    };
    let meetings: Vec<Meeting> = meetings
        .into_iter()
        .filter(|m| ids.contains(&m.id))
        .collect();
    if meetings.is_empty() {
        return;
    }
    let _busy = sv.activity.begin(ActivityKind::Transcribing);
    let _awake = cv_platform_macos::power::KeepAwake::new("VoiceCraft: finishing meetings");
    for meeting in meetings {
        log("recovery", &format!("finishing meeting {}", meeting.id.0));
        recover(sv, &meeting);
    }
    sv.set_state(|s| s.retranscription = None);
    sv.data_changed();
}

fn recover(sv: &Services, meeting: &Meeting) {
    let id = meeting.id;
    let wav = sv
        .paths
        .meeting_audio(id)
        .join(format!("{}.wav", cv_storage::audio::RECORDING_STEM));
    if wav.is_file() && !repair_wav(&wav) {
        log("recovery", "the recording could not be repaired");
    }
    let has_audio = cv_storage::audio::audio_file(&sv.paths, id).is_some();
    let transcribed = has_audio && retranscribe(sv, id, true);
    if !transcribed {
        // No recording (or it could not be read): keep the lines saved during the meeting.
        let segments = sv.storage.list_segments(id).unwrap_or_default();
        let end = segments.iter().map(|s| s.end_ms).max().unwrap_or(0);
        if meeting.ended_at_ms.is_none() {
            let _ = sv.storage.set_meeting_end(id, meeting.started_at_ms + end);
        }
        let _ = sv.storage.update_meeting_status(id, MeetingStatus::Done);
    }
    if wav.is_file() {
        recording::compress(&sv.paths, id);
    }
    log(
        "recovery",
        &format!(
            "meeting {} finished ({})",
            id.0,
            if transcribed {
                "from its recording"
            } else {
                "lines kept"
            }
        ),
    );
    super::meeting::summarize_when_finished(sv, id);
}

fn set_progress(sv: &Services, meeting: MeetingId, progress: f32, recovering: bool) {
    sv.set_state(|s| {
        s.retranscription = Some(Retranscription {
            meeting,
            progress: progress.clamp(0.0, 1.0),
            recovering,
        });
    });
}

/// Transcribes the recording of `id` and replaces its lines. Returns `false` (lines left as
/// they were) when there is no readable recording or nothing was heard in it.
fn retranscribe(sv: &Services, id: MeetingId, recovering: bool) -> bool {
    let Some(path) = cv_storage::audio::audio_file(&sv.paths, id) else {
        return false;
    };
    let Ok(meeting) = sv.storage.get_meeting(id) else {
        return false;
    };
    let previous = meeting.status;
    let _ = sv
        .storage
        .update_meeting_status(id, MeetingStatus::Transcribing);
    set_progress(sv, id, 0.0, recovering);
    sv.data_changed();

    let result = transcribe_recording(sv, id, &path, recovering);
    let ok = match result {
        Some((segments, duration_ms)) if !segments.is_empty() => {
            let duration = i64::try_from(duration_ms).unwrap_or(0);
            // The recording can be shorter than the meeting (full disk, sudden stop): what was
            // written after its end is kept.
            let mut segments = segments;
            match sv.storage.list_segments(id) {
                Ok(old) => segments.extend(lines_after(old, duration)),
                Err(_) => segments.clear(),
            }
            let saved = !segments.is_empty() && sv.storage.replace_segments(id, &segments).is_ok();
            if saved && (recovering || meeting.ended_at_ms.is_none()) {
                let last = segments.iter().map(|s| s.end_ms).max().unwrap_or(0);
                let end = meeting.started_at_ms + duration.max(last);
                let _ = sv.storage.set_meeting_end(id, end);
            }
            saved
        }
        _ => false,
    };
    let status = if recovering || previous == MeetingStatus::Transcribing {
        MeetingStatus::Done
    } else {
        previous
    };
    let _ = sv.storage.update_meeting_status(id, status);
    ok
}

/// The lines of a meeting said after the end of its recording (`duration` ms), kept when the
/// recording is transcribed again. A line across the end is kept too when most of it could be
/// missing: better said twice than lost. Their speaker numbers may not match the new ones.
fn lines_after(lines: Vec<Segment>, duration: i64) -> Vec<NewSegment> {
    lines
        .into_iter()
        .filter(|s| s.start_ms >= duration + 1_000 || s.end_ms > duration + 5_000)
        .map(|s| NewSegment {
            meeting_id: s.meeting_id,
            source: s.source,
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            text: s.text,
            speaker: None,
        })
        .collect()
}

/// A part of one channel waiting for the speech engine (and for its speaker).
struct Pending {
    source: SegmentSource,
    start_ms: u64,
    end_ms: u64,
    rx: Receiver<TranscribeResult>,
    speaker: Option<Receiver<Heard>>,
}

struct Job<'a> {
    sv: &'a Services,
    meeting: MeetingId,
    threshold: f32,
    speakers: Option<SpeakerWorker>,
    tidy: Tidy,
    pending: VecDeque<Pending>,
    done: Vec<(NewSegment, Spoken)>,
}

impl Job<'_> {
    fn queue(&mut self, source: SegmentSource, seg: LiveSegment) {
        if !is_speech_with(&seg.samples, self.threshold) {
            return;
        }
        let start_ms = seg.start_sample * 1000 / RATE;
        let end_ms = start_ms + seg.samples.len() as u64 * 1000 / RATE;
        let speaker = self
            .speakers
            .as_ref()
            .map(|worker| worker.identify(seg.samples.clone(), end_ms - start_ms, source));
        let rx = self.sv.engine.transcribe(seg.samples, Priority::Background);
        self.pending.push_back(Pending {
            source,
            start_ms,
            end_ms,
            rx,
            speaker,
        });
        while self.pending.len() > IN_FLIGHT {
            self.wait_oldest();
        }
    }

    fn wait_oldest(&mut self) {
        let Some(p) = self.pending.pop_front() else {
            return;
        };
        let Ok(Ok(words)) = p.rx.recv() else {
            return;
        };
        let text = self.tidy.line(&join_words(&words));
        if text.trim().is_empty() {
            return;
        }
        let heard = p.speaker.and_then(|rx| rx.recv().ok());
        let line = NewSegment {
            meeting_id: self.meeting,
            source: p.source,
            start_ms: i64::try_from(p.start_ms).unwrap_or(0),
            end_ms: i64::try_from(p.end_ms).unwrap_or(0),
            text,
            speaker: None,
        };
        let spoken = Spoken {
            source: p.source,
            duration_ms: p.end_ms - p.start_ms,
            embedding: heard.and_then(|h| h.embedding),
            who: Who::default_for(p.source),
        };
        self.done.push((line, spoken));
    }
}

/// Decodes and transcribes a stereo recording. Returns the lines (ordered by time) and the
/// length of the recording, or `None` when the file cannot be read.
fn transcribe_recording(
    sv: &Services,
    id: MeetingId,
    path: &Path,
    recovering: bool,
) -> Option<(Vec<NewSegment>, u64)> {
    let threshold = threshold_for(sv.settings().dictation.sensitivity);
    let segmenter = || LiveSegmenter::new(3 * RATE as usize, 15 * RATE as usize, 600, threshold);
    let (mut mic, mut tap) = (segmenter(), segmenter());
    let mut job = Job {
        sv,
        meeting: id,
        threshold,
        speakers: SpeakerWorker::start(sv),
        tidy: Tidy::new(sv),
        pending: VecDeque::new(),
        done: Vec::new(),
    };
    let mut frames: u64 = 0;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut last = 0.0_f32;
    let decoded = cv_platform_macos::media_file::decode_16k_chunks(
        path,
        2,
        &mut |chunk| {
            left.clear();
            right.clear();
            for [l, r] in chunk.as_chunks::<2>().0 {
                left.push(*l);
                right.push(*r);
            }
            frames += left.len() as u64;
            for seg in mic.push(&left) {
                job.queue(SegmentSource::Me, seg);
            }
            for seg in tap.push(&right) {
                job.queue(SegmentSource::Them, seg);
            }
        },
        &mut |p| {
            if p - last >= 0.01 {
                last = p;
                set_progress(sv, id, p * 0.98, recovering);
            }
        },
        &AtomicBool::new(false),
    );
    if let Err(e) = decoded {
        log(
            "retranscribe",
            &format!("cannot read the recording: {}", e.kind()),
        );
        return None;
    }
    if let Some(seg) = mic.finish() {
        job.queue(SegmentSource::Me, seg);
    }
    if let Some(seg) = tap.finish() {
        job.queue(SegmentSource::Them, seg);
    }
    while !job.pending.is_empty() {
        job.wait_oldest();
    }
    let mut lines = drop_echoes(job.done, |(s, _)| s);
    lines.sort_by_key(|(s, _)| (s.start_ms, s.source == SegmentSource::Them));
    let (mut segments, spoken): (Vec<NewSegment>, Vec<Spoken>) = lines.into_iter().unzip();
    let my_voice = job.speakers.as_ref().and_then(SpeakerWorker::my_voice);
    for (s, who) in segments.iter_mut().zip(speakers::settle(&spoken, my_voice)) {
        (s.source, s.speaker) = who.stored(s.source);
    }
    Some((segments, frames * 1000 / RATE))
}

/// Without headphones the microphone also hears the other participants: a "Me" line that
/// repeats what "Them" said at the same moment is dropped (as during the meeting).
fn drop_echoes<T>(segments: Vec<T>, line: impl Fn(&T) -> &NewSegment) -> Vec<T> {
    let theirs: Vec<(i64, i64, String)> = segments
        .iter()
        .map(&line)
        .filter(|s| s.source == SegmentSource::Them)
        .map(|s| (s.start_ms, s.end_ms, s.text.clone()))
        .collect();
    if theirs.is_empty() {
        return segments;
    }
    segments
        .into_iter()
        .filter(|item| {
            let s = line(item);
            if s.source != SegmentSource::Me {
                return true;
            }
            let range = (s.start_ms, s.end_ms);
            let near: Vec<&str> = theirs
                .iter()
                .filter(|(a, b, _)| echo::near(range, (*a, *b)))
                .map(|(_, _, t)| t.as_str())
                .collect();
            !echo::is_echo(&s.text, &near.join(" "))
        })
        .collect()
}

/// Completes the header of a WAV whose recording was cut short (the sizes are only written at
/// the end of a meeting): the data size becomes what the file really holds. Returns whether the
/// file is now a valid WAV.
pub fn repair_wav(path: &Path) -> bool {
    let Ok(mut bytes) = std::fs::read(path) else {
        return false;
    };
    let Some(fixed) = repaired_len(&mut bytes) else {
        return false;
    };
    bytes.truncate(fixed);
    std::fs::write(path, bytes).is_ok()
}

/// Rewrites the RIFF and data sizes in `bytes`; returns the length the file must have.
fn repaired_len(bytes: &mut [u8]) -> Option<usize> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let u32_at = |b: &[u8], at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
    };
    let mut pos = 12;
    let mut block_align: usize = 4;
    while pos + 8 <= bytes.len() {
        let size = u32_at(bytes, pos + 4)? as usize;
        if &bytes[pos..pos + 4] == b"fmt " {
            let align = bytes.get(pos + 20..pos + 22)?;
            block_align = usize::from(u16::from_le_bytes([align[0], align[1]])).max(1);
        } else if &bytes[pos..pos + 4] == b"data" {
            let start = pos + 8;
            let data = (bytes.len() - start) / block_align * block_align;
            let data32 = u32::try_from(data).ok()?;
            bytes[pos + 4..pos + 8].copy_from_slice(&data32.to_le_bytes());
            let riff = u32::try_from(start + data - 8).ok()?;
            bytes[4..8].copy_from_slice(&riff.to_le_bytes());
            return Some(start + data);
        }
        pos += 8 + size + size % 2;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recording::StereoWriter;
    use std::io::Cursor;

    /// A WAV as left by a crash: frames written, sizes in the header never completed.
    fn crashed_wav(frames: usize) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut w = StereoWriter::new(&mut cursor).expect("writer");
            w.push_left(&vec![0.25; frames]);
            w.push_right(&vec![-0.25; frames]);
            w.finish().expect("finish");
        }
        let mut bytes = cursor.into_inner();
        // Sizes as a header written before any sample (what the file holds after a crash).
        let data = bytes.windows(4).position(|w| w == b"data").expect("data");
        bytes[data + 4..data + 8].copy_from_slice(&0u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&0u32.to_le_bytes());
        // Half a frame written when the app stopped.
        bytes.extend_from_slice(&[1, 2]);
        bytes
    }

    #[test]
    fn repairs_the_header_of_a_recording_cut_short() {
        let tmp = tempfile::tempdir().expect("tmp");
        let path = tmp.path().join("recording.wav");
        std::fs::write(&path, crashed_wav(1600)).expect("write");
        assert!(repair_wav(&path));
        let reader = hound::WavReader::open(&path).expect("valid wav");
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(reader.duration(), 1600);
        let samples: Vec<i16> = reader.into_samples().map(|s| s.expect("sample")).collect();
        assert_eq!(samples.len(), 3200);
        assert!(samples[0] > 0 && samples[1] < 0);
        // Repairing a correct file changes nothing.
        let before = std::fs::read(&path).expect("read");
        assert!(repair_wav(&path));
        assert_eq!(std::fs::read(&path).expect("read"), before);
    }

    #[test]
    fn refuses_files_that_are_not_wav() {
        let tmp = tempfile::tempdir().expect("tmp");
        let path = tmp.path().join("x.wav");
        std::fs::write(&path, b"not a wav file at all").expect("write");
        assert!(!repair_wav(&path));
        assert!(!repair_wav(&tmp.path().join("missing.wav")));
        let mut no_data = b"RIFF\0\0\0\0WAVE".to_vec();
        assert_eq!(repaired_len(&mut no_data), None);
    }

    /// End to end with the real speech model: a meeting left "recording" by a crash, with a
    /// cut-short stereo WAV (synthetic voices, French on the left, English on the right), is
    /// finished at startup. Needs the installed model and macOS `say`:
    /// `cargo test -p voicecraft recovers_a_crashed_meeting -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the installed speech model"]
    fn recovers_a_crashed_meeting_end_to_end() {
        use crate::core::{Services, engine::Engine};
        use cv_domain::app::SharedState;
        use cv_domain::{Activity, Settings};
        use cv_storage::{AppPaths, NewMeeting, Storage};
        use std::process::Command as Cmd;
        use std::sync::{Arc, RwLock};

        let tmp = tempfile::tempdir().expect("tmp");
        let say = |text: &str, voice: &str, name: &str| -> Vec<f32> {
            let aiff = tmp.path().join(format!("{name}.aiff"));
            let wav = tmp.path().join(format!("{name}.wav"));
            assert!(
                Cmd::new("say")
                    .args(["-v", voice, "-o"])
                    .arg(&aiff)
                    .arg(text)
                    .status()
                    .expect("say")
                    .success()
            );
            assert!(
                Cmd::new("afconvert")
                    .args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"])
                    .arg(&aiff)
                    .arg(&wav)
                    .status()
                    .expect("afconvert")
                    .success()
            );
            hound::WavReader::open(&wav)
                .expect("wav")
                .into_samples::<i16>()
                .map(|x| f32::from(x.expect("sample")) / 32768.0)
                .collect()
        };
        let me = say(
            "Bonjour à tous, euh, je vous présente le le nouveau projet cravoïs aujourd'hui.",
            "Thomas",
            "me",
        );
        let them = say(
            "Thanks, that sounds great. When can we see the first version?",
            "Samantha",
            "them",
        );
        // Me speaks first, then a pause, then them; both channels as long as the whole.
        let gap = vec![0.0_f32; 16_000];
        let total = me.len() + gap.len() + them.len() + gap.len();
        let mut left = me.clone();
        left.resize(total, 0.0);
        let mut right = vec![0.0_f32; me.len() + gap.len()];
        right.extend_from_slice(&them);
        right.resize(total, 0.0);

        let root = tmp.path().join("data");
        let paths = AppPaths::new(&root);
        paths.ensure_dirs().expect("dirs");
        let real_models = AppPaths::default_root().expect("home").models();
        std::fs::remove_dir_all(paths.models()).expect("rm models");
        std::os::unix::fs::symlink(&real_models, paths.models()).expect("link models");
        let storage = Arc::new(Storage::open(&paths).expect("db"));
        storage
            .add_vocab("Cravoy", "VoiceCraft")
            .expect("vocabulary");
        let id = storage
            .create_meeting(NewMeeting {
                title: "Crashed".into(),
                started_at_ms: 1_000_000,
            })
            .expect("meeting");
        // One line had been saved live before the crash.
        storage
            .add_segment(NewSegment {
                meeting_id: id,
                source: SegmentSource::Me,
                start_ms: 0,
                end_ms: 3000,
                text: "bonjour".into(),
                speaker: None,
            })
            .expect("segment");
        let dir = paths.meeting_audio(id);
        std::fs::create_dir_all(&dir).expect("audio dir");
        // The recording process is really killed, a few seconds after the last word.
        let killed = tmp.path().join("killed");
        std::fs::create_dir_all(&killed).expect("mkdir");
        crate::core::recording::crash::killed_recording(
            &killed,
            &left,
            Some(&right),
            total + 16_000 * 5,
        );
        let source = AppPaths::new(&killed).meeting_audio(MeetingId(1));
        std::fs::copy(source.join("recording.wav"), dir.join("recording.wav")).expect("copy");

        let mut settings = Settings::default();
        settings.meetings.auto_summary = false;
        settings.dictation.dictation_languages = vec!["fr".into(), "en".into()];
        let activity = Activity::new();
        let engine = Engine::spawn(activity.clone()).expect("engine");
        let store = cv_models::ModelStore::new(paths.models());
        engine
            .load(store.dir(crate::core::model::spec_of(settings.transcription_model)))
            .expect("model");
        let (commands, _rx) = crate::core::command_channel();
        let sv = Services {
            storage: storage.clone(),
            paths: paths.clone(),
            state: SharedState::default(),
            settings: Arc::new(RwLock::new(settings)),
            activity,
            engine,
            i18n: Arc::new(RwLock::new(
                cv_i18n::I18n::new(cv_i18n::Lang::Fr).expect("i18n"),
            )),
            system_lang: cv_i18n::Lang::Fr,
            repaint: Arc::new(|| {}),
            commands,
        };
        // A meeting started after the app launched: it records, it must not be touched.
        let live = storage
            .create_meeting(NewMeeting {
                title: "live".into(),
                started_at_ms: 2_000_000,
            })
            .expect("live meeting");
        let started = std::time::Instant::now();
        recover_unfinished(&sv, &[id]);
        eprintln!("recovered in {:?}", started.elapsed());

        let meeting = storage.get_meeting(id).expect("meeting");
        assert_eq!(meeting.status, MeetingStatus::Done);
        let expected_end = 1_000_000 + (total as i64) * 1000 / 16_000;
        assert!(
            (0..8_000).contains(&(meeting.ended_at_ms.expect("end") - expected_end)),
            "end {:?} vs {expected_end}",
            meeting.ended_at_ms
        );
        let lines = storage.list_segments(id).expect("lines");
        for l in &lines {
            eprintln!("{:?} {:?} {} {}", l.source, l.speaker, l.start_ms, l.text);
        }
        let mine: String = lines
            .iter()
            .filter(|l| l.source == SegmentSource::Me)
            .map(|l| l.text.as_str())
            .collect();
        let theirs: String = lines
            .iter()
            .filter(|l| l.source == SegmentSource::Them)
            .map(|l| l.text.to_lowercase())
            .collect();
        assert!(mine.contains("VoiceCraft"), "{mine}");
        assert!(!mine.to_lowercase().contains("euh"), "{mine}");
        assert!(!mine.contains("le le"), "{mine}");
        assert!(theirs.contains("version"), "{theirs}");
        assert!(lines.iter().all(|l| l.text != "bonjour"));
        assert_eq!(
            storage.get_meeting(live).expect("live").status,
            MeetingStatus::Recording
        );
        // The repaired recording was compressed.
        let audio = cv_storage::audio::audio_file(&paths, id).expect("audio");
        assert_eq!(audio.extension().and_then(|e| e.to_str()), Some("m4a"));
    }

    /// Transcribes a meeting of a *copy* of a data folder again and prints how the voices were
    /// shared out: `VOICECRAFT_TEST_DATA=/copy VOICECRAFT_TEST_MEETING=20 cargo test --release
    /// -p voicecraft retranscribes_a_copy -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the installed speech model and a copy of a data folder"]
    fn retranscribes_a_copy() {
        use crate::core::{Services, engine::Engine};
        use cv_domain::app::SharedState;
        use cv_domain::{Activity, Settings};
        use cv_storage::{AppPaths, Storage};
        use std::collections::BTreeMap;
        use std::sync::{Arc, RwLock};
        let (Ok(data), Ok(meeting)) = (
            std::env::var("VOICECRAFT_TEST_DATA"),
            std::env::var("VOICECRAFT_TEST_MEETING"),
        ) else {
            return;
        };
        let id = MeetingId(meeting.parse().expect("id"));
        let paths = AppPaths::new(&data);
        let storage = Arc::new(Storage::open(&paths).expect("db"));
        let mut settings = Settings::default();
        settings.meetings.auto_summary = false;
        let activity = Activity::new();
        let engine = Engine::spawn(activity.clone()).expect("engine");
        let store = cv_models::ModelStore::new(AppPaths::default_root().expect("home").models());
        engine
            .load(store.dir(crate::core::model::spec_of(settings.transcription_model)))
            .expect("model");
        let (commands, _rx) = crate::core::command_channel();
        let sv = Services {
            storage: storage.clone(),
            paths,
            state: SharedState::default(),
            settings: Arc::new(RwLock::new(settings)),
            activity,
            engine,
            i18n: Arc::new(RwLock::new(
                cv_i18n::I18n::new(cv_i18n::Lang::Fr).expect("i18n"),
            )),
            system_lang: cv_i18n::Lang::Fr,
            repaint: Arc::new(|| {}),
            commands,
        };
        let started = std::time::Instant::now();
        assert!(retranscribe(&sv, id, false));
        eprintln!("done in {:?}", started.elapsed());
        let mut share: BTreeMap<String, (usize, i64)> = BTreeMap::new();
        for l in storage.list_segments(id).expect("lines") {
            let e = share
                .entry(format!("{:?} {:?}", l.source, l.speaker))
                .or_default();
            e.0 += 1;
            e.1 += l.end_ms - l.start_ms;
        }
        for (who, (lines, ms)) in share {
            eprintln!("{who}: {lines} lines, {} s", ms / 1000);
        }
    }

    fn line(source: SegmentSource, a: i64, text: &str) -> NewSegment {
        NewSegment {
            meeting_id: MeetingId(1),
            source,
            start_ms: a,
            end_ms: a + 4000,
            text: text.into(),
            speaker: None,
        }
    }

    #[test]
    fn lines_said_after_the_end_of_the_recording_are_kept() {
        let seg = |a: i64, b: i64, text: &str| Segment {
            id: cv_domain::SegmentId(a),
            meeting_id: MeetingId(1),
            source: SegmentSource::Them,
            start_ms: a,
            end_ms: b,
            text: text.into(),
            speaker: Some(1),
        };
        let kept: Vec<String> = lines_after(
            vec![
                seg(0, 4_000, "recorded"),
                seg(58_000, 61_000, "ends with the recording"),
                seg(59_000, 70_000, "across the end"),
                seg(80_000, 85_000, "after"),
            ],
            60_000,
        )
        .into_iter()
        .map(|s| s.text)
        .collect();
        assert_eq!(kept, ["across the end", "after"]);
    }

    #[test]
    fn echoes_of_the_others_are_dropped_from_my_lines() {
        let lines = vec![
            line(
                SegmentSource::Them,
                0,
                "we should ship the new version on monday morning",
            ),
            line(
                SegmentSource::Me,
                200,
                "we should ship the new version on monday morning",
            ),
            line(SegmentSource::Me, 9000, "sounds good to me, let us do that"),
        ];
        let kept: Vec<String> = drop_echoes(lines, |l| l)
            .into_iter()
            .map(|s| s.text)
            .collect();
        assert_eq!(kept.len(), 2);
        assert!(kept[1].starts_with("sounds good"));
        // Without system audio nothing is filtered.
        let mine = vec![line(SegmentSource::Me, 0, "hello")];
        assert_eq!(drop_echoes(mine, |l| l).len(), 1);
    }
}
