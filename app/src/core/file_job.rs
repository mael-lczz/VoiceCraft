//! Transcribing an audio or video file into a new meeting: decode on the Mac (AVFoundation),
//! cut at pauses like a live meeting, transcribe each part in the background, save as it goes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use cv_audio::level::{is_speech_with, threshold_for};
use cv_audio::segment::{LiveSegment, LiveSegmenter};
use cv_domain::app::FileJob;
use cv_domain::{ActivityKind, MeetingId};
use cv_platform_macos::media_file;
use cv_storage::{MeetingStatus, NewMeeting, NewSegment, SegmentSource};
use cv_transcription::tokenizer::join_words;

use super::engine::Priority;
use super::speakers::{self, SpeakerWorker, Spoken, Who};
use super::{Services, now_ms};

const RATE: u64 = 16_000;

/// Runs one file transcription at a time.
#[derive(Debug, Clone, Default)]
pub struct FileJobs {
    cancel: Arc<AtomicBool>,
}

impl FileJobs {
    pub fn cancel(&self, sv: &Services) {
        self.cancel.store(true, Ordering::SeqCst);
        // A finished job with an error is simply dismissed.
        sv.set_state(|s| {
            if s.file_job.as_ref().is_some_and(|j| j.failed) {
                s.file_job = None;
            }
        });
    }

    pub fn start(&self, sv: &Services, path: PathBuf) {
        if sv.state.get().file_job.as_ref().is_some_and(|j| !j.failed) {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        let cancel = self.cancel.clone();
        let sv = sv.clone();
        let _ = thread::Builder::new()
            .name("cv-file".into())
            .spawn(move || run(&sv, &path, &cancel));
    }
}

fn file_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn set_progress(sv: &Services, progress: f32) {
    sv.set_state(|s| {
        if let Some(job) = s.file_job.as_mut() {
            job.progress = progress.clamp(0.0, 1.0);
        }
    });
}

fn run(sv: &Services, path: &Path, cancel: &AtomicBool) {
    let _busy = sv.activity.begin(ActivityKind::Transcribing);
    let name = file_name(path);
    let started = now_ms();
    let Ok(id) = sv.storage.create_meeting(NewMeeting {
        title: name.clone(),
        started_at_ms: i64::try_from(started).unwrap_or(0),
    }) else {
        return;
    };
    let _ = sv
        .storage
        .update_meeting_status(id, MeetingStatus::Transcribing);
    sv.set_state(|s| {
        s.file_job = Some(FileJob {
            meeting: id,
            name,
            progress: 0.0,
            failed: false,
        });
    });
    sv.data_changed();

    // Read piece by piece and transcribed as it goes: a long file never sits in memory whole.
    let _awake = cv_platform_macos::power::KeepAwake::new("VoiceCraft: transcribing a file");
    let threshold = threshold_for(sv.settings().dictation.sensitivity);
    let mut segmenter = LiveSegmenter::new(3 * RATE as usize, 15 * RATE as usize, 600, threshold);
    let speakers = SpeakerWorker::start(sv);
    let tidy = super::tidy::Tidy::new(sv);
    let mut saved_any = false;
    let mut voices = Vec::new();
    let mut parts = 0_usize;
    let mut frames: u64 = 0;
    let mut part_done = |part: LiveSegment| {
        if cancel.load(Ordering::SeqCst) || !is_speech_with(&part.samples, threshold) {
            return;
        }
        let start_ms = part.start_sample * 1000 / RATE;
        let end_ms = start_ms + part.samples.len() as u64 * 1000 / RATE;
        let who = speakers
            .as_ref()
            .map(|w| w.identify(part.samples.clone(), end_ms - start_ms, SegmentSource::File));
        let Some(words) = transcribe(sv, part.samples) else {
            cv_storage::diagnostic::log("file", "a passage could not be transcribed");
            return;
        };
        let text = tidy.line(&join_words(&words));
        if text.trim().is_empty() {
            return;
        }
        let heard = who.and_then(|rx| rx.recv().ok());
        let who = heard.as_ref().map_or(Who::Unknown, |h| h.who);
        let (source, speaker) = who.stored(SegmentSource::File);
        if let Ok(segment) = sv.storage.add_segment(NewSegment {
            meeting_id: id,
            source,
            start_ms: i64::try_from(start_ms).unwrap_or(0),
            end_ms: i64::try_from(end_ms).unwrap_or(0),
            text,
            speaker,
        }) && let Some(heard) = heard
        {
            let spoken = Spoken {
                source: SegmentSource::File,
                duration_ms: end_ms - start_ms,
                embedding: heard.embedding,
                who,
            };
            voices.push((segment, spoken));
        }
        saved_any = true;
        parts += 1;
        if parts.is_multiple_of(5) {
            sv.data_changed();
        }
    };
    let mut last = 0.0_f32;
    let decoded = media_file::decode_16k_chunks(
        path,
        1,
        &mut |chunk| {
            frames += chunk.len() as u64;
            for part in segmenter.push(chunk) {
                part_done(part);
            }
        },
        &mut |p| {
            if p - last >= 0.01 {
                last = p;
                set_progress(sv, p);
            }
        },
        cancel,
    );
    let failed = match decoded {
        Ok(()) => {
            if let Some(part) = segmenter.finish() {
                part_done(part);
            }
            false
        }
        Err(media_file::MediaError::Cancelled) => false,
        Err(e) => {
            cv_storage::diagnostic::log("file", &format!("cannot decode the file: {}", e.kind()));
            true
        }
    };
    let duration_ms = frames * 1000 / RATE;
    let my_voice = speakers.as_ref().and_then(SpeakerWorker::my_voice);
    speakers::settle_meeting(sv, id, &voices, my_voice);
    let cancelled = cancel.load(Ordering::SeqCst);
    let status = if saved_any || (!cancelled && !failed) {
        MeetingStatus::Done
    } else {
        MeetingStatus::Failed
    };
    // A file that could not be read at all shows its error; one read in part keeps its lines.
    finish(sv, id, duration_ms, status, failed && !saved_any);
    if status == MeetingStatus::Done {
        super::meeting::summarize_when_finished(sv, id);
    }
}

/// Transcribes one passage, trying a second time when the speech engine fails.
fn transcribe(sv: &Services, samples: Vec<f32>) -> Option<Vec<cv_transcription::tokenizer::Word>> {
    if let Ok(Ok(words)) = sv
        .engine
        .transcribe(samples.clone(), Priority::Background)
        .recv()
    {
        return Some(words);
    }
    sv.engine
        .transcribe(samples, Priority::Background)
        .recv()
        .ok()?
        .ok()
}

fn finish(sv: &Services, id: MeetingId, duration_ms: u64, status: MeetingStatus, failed: bool) {
    if status == MeetingStatus::Failed && !failed {
        // Cancelled before anything was transcribed: leave no empty meeting behind.
        let _ = sv.storage.delete_meetings(&[id], false);
        sv.set_state(|s| s.file_job = None);
        sv.data_changed();
        return;
    }
    let start = sv
        .storage
        .get_meeting(id)
        .map(|m| m.started_at_ms)
        .unwrap_or(0);
    let _ = sv
        .storage
        .set_meeting_end(id, start + i64::try_from(duration_ms).unwrap_or(0));
    let _ = sv.storage.update_meeting_status(id, status);
    sv.set_state(|s| {
        s.file_job = failed.then(|| FileJob {
            meeting: id,
            name: s
                .file_job
                .as_ref()
                .map(|j| j.name.clone())
                .unwrap_or_default(),
            progress: 0.0,
            failed: true,
        });
    });
    sv.data_changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spoken file (macOS `say`, 44.1 kHz, about 25 s with pauses) read piece by piece into a
    /// new meeting. Needs the installed model:
    /// `cargo test -p voicecraft transcribes_a_spoken_file -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the installed speech model"]
    fn transcribes_a_spoken_file() {
        use crate::core::engine::Engine;
        use cv_domain::app::SharedState;
        use cv_domain::{Activity, Settings};
        use cv_storage::{AppPaths, Storage};
        use std::sync::RwLock;

        let tmp = tempfile::tempdir().expect("tmp");
        let file = tmp.path().join("cours.aiff");
        let text = "Bonjour à tous. [[slnc 2000]] Aujourd'hui nous parlons de la photosynthèse. \
            [[slnc 2000]] Les plantes transforment la lumière en énergie. [[slnc 2000]] \
            La semaine prochaine, nous verrons la respiration cellulaire.";
        assert!(
            std::process::Command::new("say")
                .args(["-v", "Thomas", "-o"])
                .arg(&file)
                .arg(text)
                .status()
                .expect("say")
                .success()
        );
        let root = tmp.path().join("data");
        let paths = AppPaths::new(&root);
        paths.ensure_dirs().expect("dirs");
        std::fs::remove_dir_all(paths.models()).expect("rm models");
        std::os::unix::fs::symlink(
            AppPaths::default_root().expect("home").models(),
            paths.models(),
        )
        .expect("link models");
        let storage = Arc::new(Storage::open(&paths).expect("db"));
        let mut settings = Settings::default();
        settings.meetings.auto_summary = false;
        let activity = Activity::new();
        let engine = Engine::spawn(activity.clone()).expect("engine");
        let store = cv_models::ModelStore::new(paths.models());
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
        run(&sv, &file, &AtomicBool::new(false));

        let meetings = storage.list_meetings(None, 10, 0).expect("meetings");
        assert_eq!(meetings.len(), 1);
        let m = &meetings[0];
        assert_eq!(m.status, MeetingStatus::Done);
        let lines = storage.list_segments(m.id).expect("lines");
        let all: String = lines
            .iter()
            .map(|l| format!("[{} ms] {}\n", l.start_ms, l.text))
            .collect();
        eprintln!("{all}");
        let lower = all.to_lowercase();
        assert!(lower.contains("photosynthèse"), "{all}");
        assert!(lower.contains("respiration"), "{all}");
        // Lines in order, the last one well after the start (times follow the file).
        assert!(lines.windows(2).all(|w| w[0].start_ms <= w[1].start_ms));
        assert!(lines.last().expect("line").start_ms > 6_000, "{all}");
        let length = m.ended_at_ms.expect("end") - m.started_at_ms;
        assert!((15_000..40_000).contains(&length), "length {length}");
        assert!(sv.state.get().file_job.is_none());
    }
}
