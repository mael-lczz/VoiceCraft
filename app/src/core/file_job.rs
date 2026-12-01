//! Transcribing an audio or video file into a new meeting: decode on the Mac (AVFoundation),
//! cut at pauses like a live meeting, transcribe each part in the background, save as it goes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use cv_audio::level::{is_speech_with, threshold_for};
use cv_audio::segment::LiveSegmenter;
use cv_domain::app::FileJob;
use cv_domain::{ActivityKind, MeetingId};
use cv_platform_macos::media_file;
use cv_storage::{MeetingStatus, NewMeeting, NewSegment, SegmentSource};
use cv_transcription::tokenizer::join_words;

use super::engine::Priority;
use super::speakers::{self, SpeakerWorker, Spoken, Who};
use super::{Services, now_ms};

const RATE: u64 = 16_000;
/// Share of the progress bar used by decoding (the rest is transcription).
const DECODE_SHARE: f32 = 0.25;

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

    let mut last = 0.0_f32;
    let decoded = media_file::decode_to_16k_mono(
        path,
        &mut |p| {
            if p - last >= 0.02 {
                last = p;
                set_progress(sv, p * DECODE_SHARE);
            }
        },
        cancel,
    );
    let samples = match decoded {
        Ok(s) => s,
        Err(media_file::MediaError::Cancelled) => {
            finish(sv, id, 0, MeetingStatus::Failed, false);
            return;
        }
        Err(e) => {
            cv_storage::diagnostic::log("file", &format!("cannot decode the file: {}", e.kind()));
            finish(sv, id, 0, MeetingStatus::Failed, true);
            return;
        }
    };
    let duration_ms = samples.len() as u64 * 1000 / RATE;
    let threshold = threshold_for(sv.settings().dictation.sensitivity);
    let mut segmenter = LiveSegmenter::new(3 * RATE as usize, 15 * RATE as usize, 600, threshold);
    let mut parts = Vec::new();
    for chunk in samples.chunks(RATE as usize) {
        parts.extend(segmenter.push(chunk));
    }
    parts.extend(segmenter.finish());
    drop(samples);

    let speakers = SpeakerWorker::start(sv);
    let tidy = super::tidy::Tidy::new(sv);
    let total = parts.len().max(1) as f32;
    let mut saved_any = false;
    let mut voices = Vec::new();
    for (index, part) in parts.into_iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        set_progress(
            sv,
            DECODE_SHARE + (1.0 - DECODE_SHARE) * index as f32 / total,
        );
        if !is_speech_with(&part.samples, threshold) {
            continue;
        }
        let start_ms = part.start_sample * 1000 / RATE;
        let end_ms = start_ms + part.samples.len() as u64 * 1000 / RATE;
        let who = speakers
            .as_ref()
            .map(|w| w.identify(part.samples.clone(), end_ms - start_ms, SegmentSource::File));
        let Ok(Ok(words)) = sv
            .engine
            .transcribe(part.samples, Priority::Background)
            .recv()
        else {
            continue;
        };
        let text = tidy.line(&join_words(&words));
        if text.trim().is_empty() {
            continue;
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
        if index % 5 == 0 {
            sv.data_changed();
        }
    }
    let my_voice = speakers.as_ref().and_then(SpeakerWorker::my_voice);
    speakers::settle_meeting(sv, id, &voices, my_voice);
    let status = if saved_any || !cancel.load(Ordering::SeqCst) {
        MeetingStatus::Done
    } else {
        MeetingStatus::Failed
    };
    finish(sv, id, duration_ms, status, false);
    if status == MeetingStatus::Done {
        super::meeting::summarize_when_finished(sv, id);
    }
}

fn finish(sv: &Services, id: MeetingId, duration_ms: u64, status: MeetingStatus, failed: bool) {
    if status == MeetingStatus::Failed && !failed {
        // Cancelled before anything was transcribed: leave no empty meeting behind.
        let _ = sv.storage.delete_meetings(&[id]);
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
