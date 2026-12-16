//! Meeting recording: microphone ("Me") and system audio ("Them"), cut into segments at
//! pauses, transcribed in the background and saved as they arrive.
//!
//! Dictation keeps working during a meeting; while it records, the meeting's microphone
//! track is silenced so dictated text does not end up in the meeting transcript.
//!
//! Stop rule: the session only ends on `Command::StopMeeting`, which only the Stop button of
//! a meeting view sends. Closing windows or clicking the pill never reaches this code.
//!
//! Pause: the microphone and the system audio are released (the Mac can sleep, the lid can be
//! closed) and the meeting stays open; on resume, recording goes on where it stopped. Paused
//! time is left out of the meeting's timeline, its recording and its length.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use cv_audio::capture::Recorder;
use cv_audio::level::{is_speech_with, threshold_for};
use cv_audio::resample::Resampler;
use cv_audio::segment::{LiveSegment, LiveSegmenter};
use cv_domain::app::{
    AiTask, Command, FailureKind, FocusTarget, LiveMeeting, MeetingAlert, Permission,
};
use cv_domain::{ActivityKind, AutoSummary, MeetingId, SegmentId};
use cv_platform_macos::system_audio::SystemAudioTap;
use cv_storage::diagnostic::log;
use cv_storage::{MeetingStatus, NewMeeting, NewSegment, SegmentSource};
use cv_transcription::tokenizer::join_words;

use super::engine::{Priority, TranscribeResult};
use super::recording::{self, MeetingRecorder};
use super::speakers::{self, Heard, SpeakerWorker, Spoken, Who};
use super::tidy::Tidy;
use super::{Services, echo, menu, now_ms};

const RATE: usize = 16_000;
const POLL: Duration = Duration::from_millis(50);
/// How often a meeting checks whether System Audio Recording was granted meanwhile.
const CHECK_PERMISSION: Duration = Duration::from_secs(2);
/// A working microphone always sends sound (silence included): nothing for this long means it
/// is gone.
const MIC_SILENT: Duration = Duration::from_secs(3);
/// How often a lost microphone is looked for again.
const MIC_RETRY: Duration = Duration::from_secs(2);
/// Times a passage is sent to the speech engine before it is given up.
const TRIES: u8 = 2;

/// Shows a meeting alert in the pill and the main window.
pub fn alert(sv: &Services, alert: MeetingAlert) {
    sv.set_state(|s| s.meeting_alert = Some((alert, now_ms())));
}

/// Handle to the running meeting (at most one).
#[derive(Debug)]
pub struct MeetingHandle {
    stop: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl MeetingHandle {
    /// Asks the session to finish (transcribes what is left, then ends).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::SeqCst);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }
}

struct Pending {
    source: SegmentSource,
    start_ms: u64,
    end_ms: u64,
    rx: Receiver<TranscribeResult>,
    /// A copy of the sound, to try again when the transcription fails.
    samples: Vec<f32>,
    tries: u8,
    /// Who spoke, when speakers are identified.
    speaker: Option<Receiver<Heard>>,
}

/// A saved line whose speaker is not known yet.
struct LateSpeaker {
    segment: SegmentId,
    /// Where it was heard.
    source: SegmentSource,
    duration_ms: u64,
    rx: Receiver<Heard>,
}

/// The voices of the meeting in progress.
#[derive(Default)]
struct Voices {
    late: Vec<LateSpeaker>,
    /// Lines whose voice is known, until the end of the meeting.
    spoken: Vec<(SegmentId, Spoken)>,
}

/// Starts a meeting. Returns `None` if one could not be created.
pub fn start(sv: &Services) -> Option<MeetingHandle> {
    let started = now_ms();
    let title = default_title(sv, started);
    let id = sv
        .storage
        .create_meeting(NewMeeting {
            title,
            started_at_ms: i64::try_from(started).unwrap_or(0),
        })
        .ok()?;
    let stop = Arc::new(AtomicBool::new(false));
    let muted = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let handle = MeetingHandle {
        stop: stop.clone(),
        muted: muted.clone(),
        paused: paused.clone(),
    };
    let sv2 = sv.clone();
    let spawned = thread::Builder::new()
        .name("cv-meeting".into())
        .spawn(move || {
            run(
                &sv2,
                id,
                started,
                &Controls {
                    stop: &stop,
                    muted: &muted,
                    paused: &paused,
                },
            );
        });
    if spawned.is_err() {
        let _ = sv.storage.update_meeting_status(id, MeetingStatus::Failed);
        log("meeting", "could not start the meeting thread");
        return None;
    }
    log("meeting", &format!("meeting {} started", id.0));
    let open_panel = sv.settings().meetings.open_panel;
    sv.set_state(|s| {
        s.meeting = Some(LiveMeeting {
            id,
            started_at_ms: started,
            mic_muted: false,
            mic_lost: false,
            pending_segments: 0,
            capturing_system_audio: false,
            paused_ms: 0,
            paused_since_ms: None,
            paused_by_sleep: false,
            resume_offer_hidden_at: None,
        });
        // Only the floating panel shows up (setting); the main window stays where it is.
        if open_panel {
            s.focus_request = Some((FocusTarget::MeetingPanel(id), now_ms()));
        }
    });
    sv.data_changed();
    menu::refresh(sv);
    Some(handle)
}

fn segmenter(threshold: f32) -> LiveSegmenter {
    LiveSegmenter::new(3 * RATE, 15 * RATE, 600, threshold)
}

/// What the user can change while the meeting runs.
struct Controls<'a> {
    stop: &'a AtomicBool,
    muted: &'a AtomicBool,
    paused: &'a AtomicBool,
}

fn run(sv: &Services, id: MeetingId, started: u64, controls: &Controls<'_>) {
    let Controls {
        stop,
        muted,
        paused,
    } = *controls;
    let _recording = sv.activity.begin(ActivityKind::Recording);
    let settings = sv.settings();
    let threshold = threshold_for(settings.dictation.sensitivity);

    let mic_uid = settings.dictation.microphone_uid.clone();
    let mut mic = match Recorder::start(mic_uid.as_deref()) {
        Ok(m) => Some(m),
        Err(e) => {
            log("meeting", &format!("microphone unavailable: {}", e.kind()));
            None
        }
    };
    let mut mic_seg = segmenter(threshold);
    // Frames of the microphone track so far, and when it last sent sound.
    let mut mic_frames: u64 = 0;
    let mut mic_heard = Instant::now();
    let mut mic_retry = Instant::now();
    let set_mic_lost = |lost: bool| {
        sv.set_state(|s| {
            if let Some(m) = s.meeting.as_mut() {
                m.mic_lost = lost;
            }
        });
    };
    if mic.is_none() {
        set_mic_lost(true);
        alert(sv, MeetingAlert::MicLost);
    }
    // Audio kept on disk (setting): stereo, microphone left, system audio right.
    let mut recorder = settings
        .meetings
        .keep_audio
        .then(|| MeetingRecorder::create(&sv.paths, id))
        .flatten();
    if settings.meetings.keep_audio && recorder.is_none() {
        log("meeting", "the recording file could not be created");
        alert(sv, MeetingAlert::AudioNotSaved);
    }
    // Keeps the Mac awake while the meeting records and its end is transcribed (not during a
    // pause).
    let keep_awake = || cv_platform_macos::power::KeepAwake::new("VoiceCraft: meeting recording");
    let mut awake = Some(keep_awake());
    // Pauses: when the current one began (wall clock, so a sleeping Mac counts) and the time
    // spent in finished ones.
    let mut pause_since: Option<u64> = None;
    let mut paused_total: u64 = 0;
    // Recorded time so far, pauses left out.
    let active_ms = |paused_total: u64| {
        now_ms()
            .saturating_sub(started)
            .saturating_sub(paused_total)
    };

    // Without the System Audio Recording permission a tap only delivers silence: ask for it
    // the first time, and (re)start the tap once it is granted.
    let want_system = settings.meetings.capture_system_audio;
    let system_permission = || sv.state.get().system_audio_permission;
    if want_system && system_permission() == Permission::NotAsked {
        super::request_system_audio(sv);
    }
    let start_tap = || {
        let tap = SystemAudioTap::start()
            .map_err(|e| {
                log(
                    "meeting",
                    &format!("system audio unavailable: {}", e.kind()),
                )
            })
            .ok()?;
        let resampler = Resampler::new(tap.sample_rate()).ok()?;
        Some((tap, resampler))
    };
    let mut tap_authorized = system_permission() == Permission::Granted;
    let mut tap = want_system.then(start_tap).flatten();
    let mut tap_seg = segmenter(threshold);
    let mut tap_raw = Vec::new();
    let show_tap = |tap_ok: bool, authorized: bool| {
        sv.set_state(|s| {
            if let Some(m) = s.meeting.as_mut() {
                m.capturing_system_audio = tap_ok && authorized;
            }
        });
    };
    show_tap(tap.is_some(), tap_authorized);
    let mut last_permission_check = Instant::now();

    let tidy = Tidy::new(sv);
    let mut pending: Vec<Pending> = Vec::new();
    let mut recent: Vec<Recent> = Vec::new();
    let mut voices = Voices::default();
    let speakers = SpeakerWorker::start(sv);
    let mut filter_echo = false;
    let mut missed: u32 = 0;
    let queue = |pending: &mut Vec<Pending>, source: SegmentSource, seg: LiveSegment| {
        if !is_speech_with(&seg.samples, threshold) {
            return;
        }
        let start_ms = seg.start_sample * 1000 / RATE as u64;
        let end_ms = start_ms + seg.samples.len() as u64 * 1000 / RATE as u64;
        let speaker = speakers
            .as_ref()
            .map(|worker| worker.identify(seg.samples.clone(), end_ms - start_ms, source));
        let rx = sv
            .engine
            .transcribe(seg.samples.clone(), Priority::Background);
        pending.push(Pending {
            source,
            start_ms,
            end_ms,
            rx,
            samples: seg.samples,
            tries: 1,
            speaker,
        });
    };

    loop {
        let stopping = stop.load(Ordering::SeqCst);
        let want_pause = paused.load(Ordering::SeqCst) && !stopping;
        if want_pause && pause_since.is_none() {
            // The microphone and the system audio are let go; what was said so far is still
            // transcribed.
            drop(mic.take());
            drop(tap.take());
            if let Some(seg) = mic_seg.finish() {
                queue(&mut pending, SegmentSource::Me, seg);
            }
            if let Some(seg) = tap_seg.finish() {
                queue(&mut pending, SegmentSource::Them, seg);
            }
            drop(awake.take());
            let now = now_ms();
            pause_since = Some(now);
            sv.set_state(|s| {
                if let Some(m) = s.meeting.as_mut() {
                    m.paused_since_ms = Some(now);
                    m.mic_lost = false;
                    m.capturing_system_audio = false;
                }
                s.meeting_level = 0.0;
            });
            menu::refresh(sv);
            log("meeting", &format!("meeting {} paused", id.0));
        } else if !want_pause && let Some(since) = pause_since.take() {
            paused_total += now_ms().saturating_sub(since);
            sv.set_state(|s| {
                if let Some(m) = s.meeting.as_mut() {
                    m.paused_since_ms = None;
                    m.paused_ms = paused_total;
                    m.paused_by_sleep = false;
                    m.resume_offer_hidden_at = None;
                }
            });
            if !stopping {
                drop(awake.replace(keep_awake()));
                // Recording goes on where it stopped: the pause is not in the timeline.
                let frame = active_ms(paused_total) * RATE as u64 / 1000;
                mic_frames = mic_frames.max(frame);
                mic_seg.restart_at(mic_frames);
                if let Some(r) = recorder.as_mut() {
                    r.pad_left_to(mic_frames);
                }
                match Recorder::start(mic_uid.as_deref()) {
                    Ok(rec) => {
                        mic = Some(rec);
                        mic_heard = Instant::now();
                    }
                    Err(e) => {
                        log("meeting", &format!("microphone unavailable: {}", e.kind()));
                        set_mic_lost(true);
                        alert(sv, MeetingAlert::MicLost);
                        mic_retry = Instant::now();
                    }
                }
                if want_system {
                    tap = start_tap();
                    tap_seg.restart_at(frame);
                    show_tap(tap.is_some(), tap_authorized);
                }
                log("meeting", &format!("meeting {} resumed", id.0));
            }
            menu::refresh(sv);
        }
        if pause_since.is_some() {
            collect(
                sv,
                id,
                &tidy,
                &mut pending,
                &mut recent,
                &mut voices,
                &mut missed,
                filter_echo,
                false,
            );
            thread::sleep(POLL);
            continue;
        }
        let mut level = 0.0_f32;
        if let Some(rec) = mic.as_mut() {
            // The sound is handed over, not kept: a long meeting does not fill the memory.
            let mut samples = rec.drain().unwrap_or_default();
            if !samples.is_empty() {
                mic_heard = Instant::now();
                // While the user dictates (push-to-talk works during a meeting), their words go
                // to the dictation, not into the meeting transcript: the "Me" track is silenced.
                let dictating = sv.activity.count(ActivityKind::Dictating) > 0;
                if muted.load(Ordering::SeqCst) || dictating {
                    samples.fill(0.0);
                }
                level = level.max(cv_audio::level::rms(&samples));
                mic_frames += samples.len() as u64;
                if let Some(r) = recorder.as_mut() {
                    r.left(&samples);
                }
                for seg in mic_seg.push(&samples) {
                    queue(&mut pending, SegmentSource::Me, seg);
                }
            }
            if rec.is_failed() || mic_heard.elapsed() >= MIC_SILENT {
                // Unplugged, Bluetooth gone…: what was said so far is kept, then it is looked
                // for again.
                log("meeting", "the microphone stopped");
                drop(mic.take());
                if let Some(seg) = mic_seg.finish() {
                    queue(&mut pending, SegmentSource::Me, seg);
                }
                set_mic_lost(true);
                alert(sv, MeetingAlert::MicLost);
                mic_retry = Instant::now();
            }
        } else if !stopping && mic_retry.elapsed() >= MIC_RETRY {
            mic_retry = Instant::now();
            // The chosen microphone, or the Mac's default one when it is not there.
            if let Ok(rec) = Recorder::start(mic_uid.as_deref()) {
                log("meeting", "the microphone is back");
                // Silence for the time it was missing: what follows stays at the right time.
                let now_frame = active_ms(paused_total) * RATE as u64 / 1000;
                mic_frames = mic_frames.max(now_frame);
                mic_seg.restart_at(mic_frames);
                if let Some(r) = recorder.as_mut() {
                    r.pad_left_to(mic_frames);
                }
                mic = Some(rec);
                mic_heard = Instant::now();
                set_mic_lost(false);
                alert(sv, MeetingAlert::MicBack);
            }
        }
        if want_system && !tap_authorized && last_permission_check.elapsed() >= CHECK_PERMISSION {
            last_permission_check = Instant::now();
            if system_permission() == Permission::Granted {
                // Granted during the meeting: a fresh tap picks up the new permission.
                tap_authorized = true;
                drop(tap.take());
                tap = start_tap();
                tap_seg.restart_at(active_ms(paused_total) * RATE as u64 / 1000);
                show_tap(tap.is_some(), true);
            }
        }
        if let Some((t, rs)) = tap.as_mut() {
            tap_raw.clear();
            t.drain_into(&mut tap_raw);
            if let Ok(conv) = rs.push(&tap_raw) {
                level = level.max(cv_audio::level::rms(&conv));
                if let Some(r) = recorder.as_mut() {
                    r.right(&conv);
                }
                for seg in tap_seg.push(&conv) {
                    queue(&mut pending, SegmentSource::Them, seg);
                }
            }
        }
        if let Some(r) = recorder.as_mut()
            && r.flush_ready()
        {
            alert(sv, MeetingAlert::AudioNotSaved);
        }
        // Same 0–1 mapping as the dictation meter, for the pill's waveform.
        let meter = (level * 8.0).sqrt().min(1.0);
        sv.state.update(|s| s.meeting_level = meter);
        if stopping {
            break;
        }
        filter_echo = tap.is_some() && tap_authorized;
        collect(
            sv,
            id,
            &tidy,
            &mut pending,
            &mut recent,
            &mut voices,
            &mut missed,
            filter_echo,
            false,
        );
        thread::sleep(POLL);
    }

    // Stop capturing, flush the last partial segments, then wait for every transcription.
    let recorded_ms = active_ms(paused_total);
    drop(mic.take());
    drop(tap.take());
    let recorded = recorder.take().is_some_and(MeetingRecorder::finish);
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
    // Passages that failed are tried again, so this may take more than one round.
    while !pending.is_empty() {
        collect(
            sv,
            id,
            &tidy,
            &mut pending,
            &mut recent,
            &mut voices,
            &mut missed,
            filter_echo,
            true,
        );
    }
    if missed > 0 {
        log(
            "meeting",
            &format!(
                "meeting {}: {missed} passages could not be transcribed",
                id.0
            ),
        );
        alert(sv, MeetingAlert::PartsMissed(missed));
    }
    let my_voice = speakers.as_ref().and_then(SpeakerWorker::my_voice);
    speakers::settle_meeting(sv, id, &voices.spoken, my_voice);
    // The end is where the recording ends: pauses and the final transcription do not count.
    let _ = sv
        .storage
        .set_meeting_end(id, i64::try_from(started + recorded_ms).unwrap_or(0));
    let _ = sv.storage.update_meeting_status(id, MeetingStatus::Done);
    sv.data_changed();
    log(
        "meeting",
        &format!(
            "meeting {} finished (system audio: {}, recording kept: {recorded})",
            id.0,
            if filter_echo { "yes" } else { "no" }
        ),
    );
    summarize_when_finished(sv, id);
    // Compress the recording (a minute or so for a long meeting) once the meeting is usable.
    if recorded && !recording::compress(&sv.paths, id) {
        log(
            "meeting",
            "the recording could not be compressed (kept as WAV)",
        );
    }
    recording::prune(sv);
    sv.data_changed();
}

/// Fewest words in a transcript worth an automatic summary.
const AUTO_SUMMARY_MIN_WORDS: usize = 40;

/// Asks for the summary of a finished meeting when "Summary at the end" is on, the meeting has
/// none yet, says enough, the AI provider has what it needs and no other AI task runs.
pub fn summarize_when_finished(sv: &Services, id: MeetingId) {
    let settings = sv.settings();
    match settings.auto_summary() {
        AutoSummary::Off => return,
        AutoSummary::NeedsConsent(_) => {
            log(
                "summary",
                "automatic summary skipped: no agreement yet to send text to this online service",
            );
            return;
        }
        AutoSummary::Allowed => {}
    }
    let state = sv.state.get();
    let has_summary = sv
        .storage
        .get_meeting(id)
        .is_ok_and(|m| m.summary.as_deref().is_some_and(|s| !s.trim().is_empty()));
    let words: usize = sv
        .storage
        .list_segments(id)
        .unwrap_or_default()
        .iter()
        .map(|s| s.text.split_whitespace().count())
        .sum();
    if has_summary || words < AUTO_SUMMARY_MIN_WORDS {
        return;
    }
    if !state.api_keys.get(settings.ai.provider) {
        log(
            "summary",
            "automatic summary skipped: no API key for the provider",
        );
        super::ai::summary_failed(sv, id, FailureKind::AiNoKey);
        return;
    }
    let busy = matches!(
        state.ai,
        Some(
            AiTask::Summarizing { .. }
                | AiTask::Merging { .. }
                | AiTask::Answering { .. }
                | AiTask::AnsweringAll { .. }
        )
    );
    if busy {
        log(
            "summary",
            "automatic summary skipped: another AI request is running",
        );
        super::ai::summary_failed(sv, id, FailureKind::AiBusy);
        return;
    }
    log("summary", &format!("automatic summary of meeting {}", id.0));
    let _ = sv.commands.send(Command::Summarize {
        meeting: id,
        prompt: None,
    });
}

/// A line saved recently, kept to filter microphone echo.
struct Recent {
    id: SegmentId,
    source: SegmentSource,
    start_ms: i64,
    end_ms: i64,
    text: String,
}

/// How long saved lines are kept for the echo filter.
const RECENT_MS: i64 = 60_000;

/// "Them" text said around a time range.
fn their_text(recent: &[Recent], range: (i64, i64), extra: Option<(&str, (i64, i64))>) -> String {
    let mut parts: Vec<&str> = recent
        .iter()
        .filter(|r| r.source == SegmentSource::Them && echo::near(range, (r.start_ms, r.end_ms)))
        .map(|r| r.text.as_str())
        .collect();
    if let Some((text, other)) = extra
        && echo::near(range, other)
    {
        parts.push(text);
    }
    parts.join(" ")
}

/// Saves finished transcriptions; with `wait`, blocks until all are done. With `filter_echo`
/// (system audio captured), "Me" lines that repeat what "Them" just said are dropped.
#[allow(clippy::too_many_arguments)]
fn collect(
    sv: &Services,
    id: MeetingId,
    tidy: &Tidy,
    pending: &mut Vec<Pending>,
    recent: &mut Vec<Recent>,
    voices: &mut Voices,
    missed: &mut u32,
    filter_echo: bool,
    wait: bool,
) {
    let mut saved = attach_speakers(sv, voices, wait);
    pending.retain_mut(|p| {
        let result = if wait {
            p.rx.recv().ok()
        } else {
            p.rx.try_recv().ok()
        };
        match result {
            None => !wait,
            Some(Ok(words)) => {
                let text = tidy.line(&join_words(&words));
                if text.trim().is_empty() {
                    return false;
                }
                let start_ms = i64::try_from(p.start_ms).unwrap_or(0);
                let end_ms = i64::try_from(p.end_ms).unwrap_or(0);
                let range = (start_ms, end_ms);
                if filter_echo {
                    match p.source {
                        SegmentSource::Me => {
                            if echo::is_echo(&text, &their_text(recent, range, None)) {
                                return false;
                            }
                        }
                        SegmentSource::Them => {
                            // A "Me" line saved before this one may be its echo.
                            let echoes: Vec<SegmentId> = recent
                                .iter()
                                .filter(|r| {
                                    r.source == SegmentSource::Me
                                        && echo::near(range, (r.start_ms, r.end_ms))
                                })
                                .filter(|r| {
                                    let mine = (r.start_ms, r.end_ms);
                                    let theirs = their_text(recent, mine, Some((&text, range)));
                                    echo::is_echo(&r.text, &theirs)
                                })
                                .map(|r| r.id)
                                .collect();
                            for echo_id in echoes {
                                if sv.storage.delete_segment(echo_id).unwrap_or(false) {
                                    saved = true;
                                }
                                recent.retain(|r| r.id != echo_id);
                            }
                        }
                        SegmentSource::File => {}
                    }
                }
                if let Ok(seg_id) = sv.storage.add_segment(NewSegment {
                    meeting_id: id,
                    source: p.source,
                    start_ms,
                    end_ms,
                    text: text.clone(),
                    speaker: None,
                }) {
                    if let Some(rx) = p.speaker.take() {
                        voices.late.push(LateSpeaker {
                            segment: seg_id,
                            source: p.source,
                            duration_ms: p.end_ms - p.start_ms,
                            rx,
                        });
                    }
                    recent.push(Recent {
                        id: seg_id,
                        source: p.source,
                        start_ms,
                        end_ms,
                        text,
                    });
                    saved = true;
                }
                false
            }
            Some(Err(_)) if p.tries < TRIES => {
                // Tried once more (the speech engine may have been reloading).
                p.tries += 1;
                p.rx = sv
                    .engine
                    .transcribe(p.samples.clone(), Priority::Background);
                true
            }
            Some(Err(_)) => {
                *missed += 1;
                false
            }
        }
    });
    if let Some(latest) = recent.iter().map(|r| r.end_ms).max() {
        recent.retain(|r| r.end_ms > latest - RECENT_MS);
    }
    let left = pending.len();
    sv.state.update(|s| {
        if let Some(m) = s.meeting.as_mut() {
            m.pending_segments = left;
        }
    });
    if wait {
        // The last lines were saved just now: their speakers too.
        saved |= attach_speakers(sv, voices, true);
    }
    if saved {
        sv.data_changed();
    }
}

/// Stores the speakers that have been worked out since the lines were saved; with `wait`,
/// blocks for the rest. Returns whether anything changed.
fn attach_speakers(sv: &Services, voices: &mut Voices, wait: bool) -> bool {
    let mut changed = false;
    let Voices { late, spoken } = voices;
    late.retain(|l| {
        let answer = if wait {
            l.rx.recv().ok()
        } else {
            match l.rx.try_recv() {
                Ok(a) => Some(a),
                Err(crossbeam_channel::TryRecvError::Empty) => return true,
                Err(crossbeam_channel::TryRecvError::Disconnected) => None,
            }
        };
        let Some(Heard { who, embedding }) = answer else {
            return false;
        };
        if who != Who::default_for(l.source) {
            let (source, speaker) = who.stored(l.source);
            changed |= sv
                .storage
                .set_segment_who(l.segment, source, speaker)
                .is_ok();
        }
        spoken.push((
            l.segment,
            Spoken {
                source: l.source,
                duration_ms: l.duration_ms,
                embedding,
                who,
            },
        ));
        false
    });
    changed
}

/// Default meeting title: the date and time the recording started.
pub fn default_title(sv: &Services, started_ms: u64) -> String {
    cv_ui::format::format_local(
        i64::try_from(started_ms).unwrap_or(0),
        &sv.t("meeting-title-format"),
    )
}

/// Meetings still called by the former default title ("Meeting" / "Réunion") get their start
/// date and time as title.
pub fn retitle_old_defaults(sv: &Services) {
    let Ok(meetings) = sv.storage.list_meetings(None, 100_000, 0) else {
        return;
    };
    let mut changed = false;
    for m in meetings {
        if matches!(m.title.trim(), "Réunion" | "Meeting" | "") {
            let title = default_title(sv, u64::try_from(m.started_at_ms).unwrap_or(0));
            changed |= sv.storage.update_meeting_title(m.id, &title).is_ok();
        }
    }
    if changed {
        sv.data_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::Engine;
    use cv_domain::app::SharedState;
    use cv_domain::{Activity, ProviderKind, Settings};
    use cv_storage::{AppPaths, Storage};
    use std::sync::RwLock;

    #[test]
    fn a_passage_that_cannot_be_transcribed_is_tried_again_then_counted() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let storage = Arc::new(Storage::open(&paths).expect("db"));
        let id = storage
            .create_meeting(NewMeeting {
                title: "M".into(),
                started_at_ms: 0,
            })
            .expect("meeting");
        let (commands, _rx) = crate::core::command_channel();
        let activity = Activity::new();
        // No speech model loaded: every transcription fails.
        let sv = Services {
            storage: storage.clone(),
            paths,
            state: SharedState::default(),
            settings: Arc::new(RwLock::new(Settings::default())),
            activity: activity.clone(),
            engine: Engine::spawn(activity).expect("engine"),
            i18n: Arc::new(RwLock::new(
                cv_i18n::I18n::new(cv_i18n::Lang::Fr).expect("i18n"),
            )),
            system_lang: cv_i18n::Lang::Fr,
            repaint: Arc::new(|| {}),
            commands,
        };
        let samples = vec![0.1_f32; 16_000];
        let mut pending = vec![Pending {
            source: SegmentSource::Me,
            start_ms: 0,
            end_ms: 1000,
            rx: sv.engine.transcribe(samples.clone(), Priority::Background),
            samples,
            tries: 1,
            speaker: None,
        }];
        let tidy = Tidy::new(&sv);
        let (mut recent, mut voices, mut missed) = (Vec::new(), Voices::default(), 0);
        let mut rounds = 0;
        while !pending.is_empty() {
            rounds += 1;
            collect(
                &sv,
                id,
                &tidy,
                &mut pending,
                &mut recent,
                &mut voices,
                &mut missed,
                false,
                true,
            );
        }
        assert_eq!((rounds, missed), (2, 1));
        assert!(storage.list_segments(id).expect("lines").is_empty());
    }

    #[test]
    fn no_automatic_summary_goes_online_before_the_user_agrees() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let storage = Arc::new(Storage::open(&paths).expect("db"));
        let id = storage
            .create_meeting(NewMeeting {
                title: "M".into(),
                started_at_ms: 0,
            })
            .expect("meeting");
        storage
            .add_segment(NewSegment {
                meeting_id: id,
                source: SegmentSource::Me,
                start_ms: 0,
                end_ms: 1000,
                text: "word ".repeat(AUTO_SUMMARY_MIN_WORDS),
                speaker: None,
            })
            .expect("line");
        let mut settings = Settings::default();
        settings.ai.provider = ProviderKind::Mistral;
        let state = SharedState::default();
        state.update(|s| s.api_keys.set(ProviderKind::Mistral, true));
        let (commands, rx) = crate::core::command_channel();
        let activity = Activity::new();
        let sv = Services {
            storage,
            paths,
            state,
            settings: Arc::new(RwLock::new(settings)),
            activity: activity.clone(),
            engine: Engine::spawn(activity).expect("engine"),
            i18n: Arc::new(RwLock::new(
                cv_i18n::I18n::new(cv_i18n::Lang::Fr).expect("i18n"),
            )),
            system_lang: cv_i18n::Lang::Fr,
            repaint: Arc::new(|| {}),
            commands,
        };
        summarize_when_finished(&sv, id);
        assert!(rx.try_recv().is_err(), "nothing may be sent");
        if let Ok(mut s) = sv.settings.write() {
            s.meetings.auto_summary_consent = s.ai.online_service();
        }
        summarize_when_finished(&sv, id);
        assert!(matches!(rx.try_recv(), Ok(Command::Summarize { .. })));
    }
}
