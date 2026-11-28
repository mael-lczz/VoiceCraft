//! Meeting recording: microphone ("Me") and system audio ("Them"), cut into segments at
//! pauses, transcribed in the background and saved as they arrive.
//!
//! Dictation keeps working during a meeting; while it records, the meeting's microphone
//! track is silenced so dictated text does not end up in the meeting transcript.
//!
//! Stop rule: the session only ends on `Command::StopMeeting`, which only the Stop button of
//! a meeting view sends. Closing windows or clicking the pill never reaches this code.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crossbeam_channel::Receiver;
use cv_audio::capture::Recorder;
use cv_audio::level::{is_speech_with, threshold_for};
use cv_audio::resample::Resampler;
use cv_audio::segment::{LiveSegment, LiveSegmenter};
use cv_domain::app::{FocusTarget, LiveMeeting};
use cv_domain::{ActivityKind, MeetingId};
use cv_platform_macos::system_audio::SystemAudioTap;
use cv_storage::{MeetingStatus, NewMeeting, NewSegment, SegmentSource};
use cv_transcription::tokenizer::join_words;

use super::engine::{Priority, TranscribeResult};
use super::{Services, menu, now_ms};

const RATE: usize = 16_000;
const POLL: Duration = Duration::from_millis(50);

/// Handle to the running meeting (at most one).
#[derive(Debug)]
pub struct MeetingHandle {
    stop: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
}

impl MeetingHandle {
    /// Asks the session to finish (transcribes what is left, then ends).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::SeqCst);
    }
}

struct Pending {
    source: SegmentSource,
    start_ms: u64,
    end_ms: u64,
    rx: Receiver<TranscribeResult>,
}

/// Starts a meeting. Returns `None` if one could not be created.
pub fn start(sv: &Services) -> Option<MeetingHandle> {
    let started = now_ms();
    let title = sv.t("meeting-default-title");
    let id = sv
        .storage
        .create_meeting(NewMeeting {
            title,
            started_at_ms: i64::try_from(started).unwrap_or(0),
        })
        .ok()?;
    let stop = Arc::new(AtomicBool::new(false));
    let muted = Arc::new(AtomicBool::new(false));
    let handle = MeetingHandle {
        stop: stop.clone(),
        muted: muted.clone(),
    };
    let sv2 = sv.clone();
    let spawned = thread::Builder::new()
        .name("cv-meeting".into())
        .spawn(move || run(&sv2, id, started, &stop, &muted));
    if spawned.is_err() {
        let _ = sv.storage.update_meeting_status(id, MeetingStatus::Failed);
        return None;
    }
    sv.set_state(|s| {
        s.meeting = Some(LiveMeeting {
            id,
            started_at_ms: started,
            mic_muted: false,
            pending_segments: 0,
            capturing_system_audio: false,
        });
        s.focus_request = Some((FocusTarget::MeetingWindow(id), now_ms()));
    });
    sv.data_changed();
    menu::refresh(sv);
    Some(handle)
}

fn segmenter(threshold: f32) -> LiveSegmenter {
    LiveSegmenter::new(3 * RATE, 15 * RATE, 600, threshold)
}

fn run(sv: &Services, id: MeetingId, started: u64, stop: &AtomicBool, muted: &AtomicBool) {
    let _recording = sv.activity.begin(ActivityKind::Recording);
    let settings = sv.settings();
    let threshold = threshold_for(settings.dictation.sensitivity);

    let mut mic = Recorder::start(settings.dictation.microphone_uid.as_deref()).ok();
    let mut mic_seg = segmenter(threshold);

    let mut tap = if settings.meetings.capture_system_audio {
        SystemAudioTap::start().ok()
    } else {
        None
    };
    let mut tap_resampler = tap
        .as_ref()
        .and_then(|t| Resampler::new(t.sample_rate()).ok());
    let mut tap_seg = segmenter(threshold);
    let mut tap_raw = Vec::new();
    let has_tap = tap.is_some() && tap_resampler.is_some();
    sv.set_state(|s| {
        if let Some(m) = s.meeting.as_mut() {
            m.capturing_system_audio = has_tap;
        }
    });

    let mut pending: Vec<Pending> = Vec::new();
    let queue = |pending: &mut Vec<Pending>, source: SegmentSource, seg: LiveSegment| {
        if !is_speech_with(&seg.samples, threshold) {
            return;
        }
        let start_ms = seg.start_sample * 1000 / RATE as u64;
        let end_ms = start_ms + seg.samples.len() as u64 * 1000 / RATE as u64;
        let rx = sv.engine.transcribe(seg.samples, Priority::Background);
        pending.push(Pending {
            source,
            start_ms,
            end_ms,
            rx,
        });
    };

    loop {
        let stopping = stop.load(Ordering::SeqCst);
        let mut level = 0.0_f32;
        if let Some(rec) = mic.as_mut()
            && let Ok(new) = rec.poll()
        {
            // While the user dictates (push-to-talk works during a meeting), their words go
            // to the dictation, not into the meeting transcript: the "Me" track is silenced.
            let dictating = sv.activity.count(ActivityKind::Dictating) > 0;
            let samples: Vec<f32> = if muted.load(Ordering::SeqCst) || dictating {
                vec![0.0; new.len()]
            } else {
                new.to_vec()
            };
            level = level.max(cv_audio::level::rms(&samples));
            for seg in mic_seg.push(&samples) {
                queue(&mut pending, SegmentSource::Me, seg);
            }
        }
        if let (Some(t), Some(rs)) = (tap.as_mut(), tap_resampler.as_mut()) {
            tap_raw.clear();
            t.drain_into(&mut tap_raw);
            if let Ok(conv) = rs.push(&tap_raw) {
                level = level.max(cv_audio::level::rms(&conv));
                for seg in tap_seg.push(&conv) {
                    queue(&mut pending, SegmentSource::Them, seg);
                }
            }
        }
        // Same 0–1 mapping as the dictation meter, for the pill's waveform.
        let meter = (level * 8.0).sqrt().min(1.0);
        sv.state.update(|s| s.meeting_level = meter);
        if stopping {
            break;
        }
        collect(sv, id, &mut pending, false);
        thread::sleep(POLL);
    }

    // Stop capturing, flush the last partial segments, then wait for every transcription.
    drop(mic.take());
    drop(tap.take());
    if let Some(seg) = mic_seg.finish() {
        queue(&mut pending, SegmentSource::Me, seg);
    }
    if let Some(seg) = tap_seg.finish() {
        queue(&mut pending, SegmentSource::Them, seg);
    }
    let _ = sv
        .storage
        .update_meeting_status(id, MeetingStatus::Transcribing);
    sv.set_state(|s| {
        s.meeting = None;
        s.meeting_level = 0.0;
    });
    menu::refresh(sv);
    collect(sv, id, &mut pending, true);
    let _ = sv
        .storage
        .set_meeting_end(id, i64::try_from(now_ms()).unwrap_or(0));
    let _ = sv.storage.update_meeting_status(id, MeetingStatus::Done);
    let _ = started;
    sv.data_changed();
}

/// Saves finished transcriptions; with `wait`, blocks until all are done.
fn collect(sv: &Services, id: MeetingId, pending: &mut Vec<Pending>, wait: bool) {
    let mut saved = false;
    pending.retain(|p| {
        let result = if wait {
            p.rx.recv().ok()
        } else {
            p.rx.try_recv().ok()
        };
        match result {
            None => !wait,
            Some(Ok(words)) => {
                let text = join_words(&words);
                if !text.trim().is_empty() {
                    let _ = sv.storage.add_segment(NewSegment {
                        meeting_id: id,
                        source: p.source,
                        start_ms: i64::try_from(p.start_ms).unwrap_or(0),
                        end_ms: i64::try_from(p.end_ms).unwrap_or(0),
                        text,
                    });
                    saved = true;
                }
                false
            }
            Some(Err(_)) => false,
        }
    });
    let left = pending.len();
    sv.state.update(|s| {
        if let Some(m) = s.meeting.as_mut() {
            m.pending_segments = left;
        }
    });
    if saved {
        sv.data_changed();
    }
}
