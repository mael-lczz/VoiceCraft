//! Telling voices apart in meetings, for what the microphone hears (a lecture, people in the
//! room) as well as for the Mac's sound. A worker thread owns the voice model and the grouping
//! of one meeting (or one file); the speech queue never waits for it. Answers given while the
//! meeting runs are provisional: [`settle`] groups all the voices again at the end. The model
//! (15 MB) downloads in the background the first time it is needed; without it, meetings
//! work as before, without the speaker split.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use cv_domain::{MeetingId, SegmentId};
use cv_models::{Downloader, ModelSpec, ModelStatus, ModelStore, UreqSource};
use cv_storage::SegmentSource;
use cv_transcription::speakers::{SpeakerClusters, SpeakerEmbedder, cosine, group};

use super::{Services, voice};

/// One download at a time, whatever starts it.
static DOWNLOADING: AtomicBool = AtomicBool::new(false);

/// Where the model is when it is fully installed. Otherwise starts a background download
/// (when the setting is on) and returns `None`.
pub fn installed_dir(sv: &Services) -> Option<PathBuf> {
    let store = ModelStore::new(sv.paths.models());
    let spec = ModelSpec::speaker_embedding();
    if store.status(spec) == ModelStatus::Installed {
        return Some(store.dir(spec));
    }
    if !DOWNLOADING.swap(true, Ordering::SeqCst) {
        let spawned = thread::Builder::new()
            .name("cv-speaker-download".into())
            .spawn(move || {
                let downloader = Downloader::with_default_space(store, Arc::new(UreqSource::new()));
                let _ = downloader.download(spec, &AtomicBool::new(false), &mut |_| {});
                DOWNLOADING.store(false, Ordering::SeqCst);
            });
        if spawned.is_err() {
            DOWNLOADING.store(false, Ordering::SeqCst);
        }
    }
    None
}

/// Cosine from which a voice is the user's (their dictations against their lines).
const MY_VOICE: f32 = 0.5;
/// Without knowing the user's voice, a meeting is a call when the Mac's sound is at least this
/// share of the speech: then the main voice in the microphone is the user.
const CALL_SHARE: f32 = 0.1;

/// Who said a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Me,
    /// One of the other people (0-based).
    Person(u32),
    /// Somebody else, not told apart.
    Unknown,
}

impl Who {
    /// How it is stored for a line heard in `heard` (the microphone, the Mac's sound, a file).
    pub fn stored(self, heard: SegmentSource) -> (SegmentSource, Option<u32>) {
        let others = match heard {
            SegmentSource::File => SegmentSource::File,
            SegmentSource::Me | SegmentSource::Them => SegmentSource::Them,
        };
        match self {
            Self::Me => (SegmentSource::Me, None),
            Self::Person(n) => (others, Some(n)),
            Self::Unknown => (others, None),
        }
    }

    /// Before any voice is known: the microphone is the user.
    pub fn default_for(heard: SegmentSource) -> Self {
        match heard {
            SegmentSource::Me => Self::Me,
            SegmentSource::Them | SegmentSource::File => Self::Unknown,
        }
    }
}

/// The answer for one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub who: Who,
    pub embedding: Option<Vec<f32>>,
}

/// A line heard, as remembered until the end of the meeting.
#[derive(Debug, Clone, PartialEq)]
pub struct Spoken {
    /// Where it was heard.
    pub source: SegmentSource,
    pub duration_ms: u64,
    pub embedding: Option<Vec<f32>>,
    /// Who it was given to so far.
    pub who: Who,
}

struct Job {
    samples: Vec<f32>,
    duration_ms: u64,
    source: SegmentSource,
    reply: Sender<Heard>,
}

/// Handle to the speaker worker of one meeting. Dropping it stops the worker.
#[derive(Debug)]
pub struct SpeakerWorker {
    jobs: Sender<Job>,
    my_voice: Option<Vec<f32>>,
}

impl SpeakerWorker {
    /// Starts the worker when the setting is on and the model is installed.
    pub fn start(sv: &Services) -> Option<Self> {
        if !sv.settings().meetings.identify_speakers {
            return None;
        }
        let dir = installed_dir(sv)?;
        let my_voice = voice::known(sv);
        let (jobs, rx) = unbounded::<Job>();
        let known = my_voice.clone();
        thread::Builder::new()
            .name("cv-speakers".into())
            .spawn(move || work(&dir, known, &rx))
            .ok()?;
        Some(Self { jobs, my_voice })
    }

    /// The user's voice, when it is known.
    pub fn my_voice(&self) -> Option<&[f32]> {
        self.my_voice.as_deref()
    }

    /// Asks who said this audio. The answer arrives later.
    pub fn identify(
        &self,
        samples: Vec<f32>,
        duration_ms: u64,
        source: SegmentSource,
    ) -> Receiver<Heard> {
        let (reply, rx) = bounded(1);
        let _ = self.jobs.send(Job {
            samples,
            duration_ms,
            source,
            reply,
        });
        rx
    }
}

fn work(dir: &std::path::Path, my_voice: Option<Vec<f32>>, jobs: &Receiver<Job>) {
    let mut embedder = SpeakerEmbedder::load(dir).ok();
    let mut live = Live::new(my_voice);
    for job in jobs {
        let embedding = embedder.as_mut().and_then(|e| e.embed(&job.samples).ok());
        let who = match &embedding {
            Some(e) => live.who(e, job.duration_ms, job.source),
            None => Who::default_for(job.source),
        };
        let _ = job.reply.send(Heard { who, embedding });
    }
}

/// Answers given while the meeting runs.
#[derive(Debug, Default)]
struct Live {
    clusters: SpeakerClusters,
    my_voice: Option<Vec<f32>>,
    /// Without a known voice: the first voice heard in the microphone is taken for the user.
    me: Option<u32>,
    /// Cluster → person number shown.
    persons: HashMap<u32, u32>,
}

impl Live {
    fn new(my_voice: Option<Vec<f32>>) -> Self {
        Self {
            my_voice,
            ..Self::default()
        }
    }

    fn who(&mut self, embedding: &[f32], duration_ms: u64, source: SegmentSource) -> Who {
        let mic = source == SegmentSource::Me;
        if let Some(mine) = &self.my_voice
            && source != SegmentSource::Them
            && cosine(mine, embedding) >= MY_VOICE
        {
            return Who::Me;
        }
        let Some(cluster) = self.clusters.assign(embedding, duration_ms) else {
            return Who::default_for(source);
        };
        if mic && self.my_voice.is_none() && *self.me.get_or_insert(cluster) == cluster {
            return Who::Me;
        }
        let next = u32::try_from(self.persons.len()).unwrap_or(u32::MAX);
        Who::Person(*self.persons.entry(cluster).or_insert(next))
    }
}

/// Who said each line of a finished meeting, from all its voices.
pub fn settle(lines: &[Spoken], my_voice: Option<&[f32]>) -> Vec<Who> {
    let heard: Vec<(usize, (&[f32], u64))> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| Some((i, (l.embedding.as_deref()?, l.duration_ms))))
        .collect();
    let mut out: Vec<Who> = lines.iter().map(|l| Who::default_for(l.source)).collect();
    if heard.is_empty() {
        return out;
    }
    let clips: Vec<(&[f32], u64)> = heard.iter().map(|(_, c)| *c).collect();
    let groups = group(&clips);
    let count = groups.iter().max().map_or(0, |g| g + 1);
    // Average voice of each group, and how long it speaks in the microphone / elsewhere.
    let mut centre: Vec<Vec<f32>> = vec![vec![0.0; clips[0].0.len()]; count];
    let mut mic = vec![0_u64; count];
    let mut elsewhere = vec![0_u64; count];
    for ((line, (embedding, ms)), g) in heard.iter().zip(&groups) {
        centre[*g]
            .iter_mut()
            .zip(*embedding)
            .for_each(|(s, x)| *s += x * *ms as f32);
        if lines[*line].source == SegmentSource::Me {
            mic[*g] += ms;
        } else {
            elsewhere[*g] += ms;
        }
    }
    let files = lines.iter().any(|l| l.source == SegmentSource::File);
    let (mic_total, them_total): (u64, u64) = (mic.iter().sum(), elsewhere.iter().sum());
    let me: Option<usize> = match my_voice {
        Some(mine) => (0..count)
            .filter(|g| files || mic[*g] > elsewhere[*g])
            .map(|g| (g, cosine(mine, &centre[g])))
            .filter(|(_, s)| *s >= MY_VOICE)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(g, _)| g),
        None => {
            let voices: Vec<usize> = (0..count).filter(|g| mic[*g] > elsewhere[*g]).collect();
            let call = them_total as f32 >= CALL_SHARE * (mic_total + them_total) as f32;
            if call || voices.len() == 1 {
                voices.into_iter().max_by_key(|g| mic[*g])
            } else {
                // Several people in the room and nobody known: nobody is taken for the user.
                None
            }
        }
    };
    let mut persons: HashMap<usize, u32> = HashMap::new();
    for ((line, (embedding, _)), g) in heard.iter().zip(&groups) {
        let l = &lines[*line];
        let remote = l.source == SegmentSource::Them;
        // A few words of the user among much longer speech, too little for a group of their own.
        let alone = my_voice.is_some_and(|mine| {
            let s = cosine(mine, embedding);
            s >= MY_VOICE && s > cosine(&centre[*g], embedding)
        });
        out[*line] = if !remote && (me == Some(*g) || alone) {
            Who::Me
        } else if me == Some(*g) {
            // The user's voice does not come from the Mac's sound: somebody alike.
            Who::Unknown
        } else {
            let next = u32::try_from(persons.len()).unwrap_or(u32::MAX);
            Who::Person(*persons.entry(*g).or_insert(next))
        };
    }
    // Lines without a voice print follow the line before them (same source).
    let mut last: HashMap<SegmentSource, Who> = HashMap::new();
    for (l, who) in lines.iter().zip(out.iter_mut()) {
        if l.embedding.is_some() {
            last.insert(l.source, *who);
        } else if let Some(before) = last.get(&l.source) {
            *who = *before;
        }
    }
    out
}

/// Person numbers shown during the meeting → numbers of [`settle`] (who shares most speech).
pub fn moved_numbers(lines: &[Spoken], settled: &[Who]) -> HashMap<u32, u32> {
    let mut shared: HashMap<(u32, u32), u64> = HashMap::new();
    for (l, who) in lines.iter().zip(settled) {
        if let (Who::Person(old), Who::Person(new)) = (l.who, who) {
            *shared.entry((old, *new)).or_default() += l.duration_ms;
        }
    }
    let mut pairs: Vec<((u32, u32), u64)> = shared.into_iter().collect();
    pairs.sort_by_key(|(pair, ms)| (std::cmp::Reverse(*ms), *pair));
    let mut out: HashMap<u32, u32> = HashMap::new();
    let mut taken = std::collections::HashSet::new();
    for ((old, new), _) in pairs {
        if !out.contains_key(&old) && taken.insert(new) {
            out.insert(old, new);
        }
    }
    out
}

/// Gives the lines of a finished meeting to their speakers for good. Lines the user corrected
/// during the meeting keep the person the user chose, and names follow their person.
pub fn settle_meeting(
    sv: &Services,
    id: MeetingId,
    spoken: &[(SegmentId, Spoken)],
    my_voice: Option<&[f32]>,
) {
    if spoken.is_empty() {
        return;
    }
    let lines: Vec<Spoken> = spoken.iter().map(|(_, l)| l.clone()).collect();
    let settled = settle(&lines, my_voice);
    let stored: HashMap<SegmentId, (SegmentSource, Option<u32>)> = sv
        .storage
        .list_segments(id)
        .unwrap_or_default()
        .into_iter()
        .map(|s| (s.id, (s.source, s.speaker)))
        .collect();
    let moved = moved_numbers(&lines, &settled);
    for ((segment, line), who) in spoken.iter().zip(&settled) {
        let Some(now) = stored.get(segment) else {
            continue;
        };
        let wanted = if *now == line.who.stored(line.source) {
            who.stored(line.source)
        } else {
            // Corrected by hand: the same person, under their new number.
            let number = now.1.and_then(|n| moved.get(&n).copied());
            (now.0, number.or(now.1))
        };
        if wanted != *now {
            let _ = sv.storage.set_segment_who(*segment, wanted.0, wanted.1);
        }
    }
    if let Ok(names) = sv.storage.speaker_names(id)
        && !names.is_empty()
    {
        let names = names
            .into_iter()
            .filter_map(|(old, name)| Some((*moved.get(&old)?, name)))
            .collect();
        let _ = sv.storage.replace_speaker_names(id, &names);
    }
    let persons = settled
        .iter()
        .filter_map(|w| match w {
            Who::Person(n) => Some(n + 1),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    cv_storage::diagnostic::log(
        "speakers",
        &format!(
            "meeting {}: {} lines, {persons} other voices, own voice {}",
            id.0,
            lines.len(),
            if my_voice.is_some() {
                "known"
            } else {
                "unknown"
            }
        ),
    );
    sv.data_changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice_of(v: usize, k: usize) -> Vec<f32> {
        let mut e = vec![0.0; 16];
        e[v] = 1.0;
        e[8 + (v * 3 + k) % 8] = 0.5;
        e
    }

    fn line(source: SegmentSource, v: usize, k: usize) -> Spoken {
        Spoken {
            source,
            duration_ms: 6_000,
            embedding: Some(voice_of(v, k)),
            who: Who::default_for(source),
        }
    }

    use SegmentSource::{File, Me, Them};

    #[test]
    fn a_lecture_is_not_the_user_once_their_voice_is_known() {
        let lines: Vec<Spoken> = (0..12).map(|k| line(Me, 1, k)).collect();
        let mine = voice_of(0, 0);
        assert!(
            settle(&lines, Some(&mine))
                .iter()
                .all(|w| *w == Who::Person(0))
        );
        // Not known: a single voice in the microphone is the user, as before.
        assert!(settle(&lines, None).iter().all(|w| *w == Who::Me));
    }

    #[test]
    fn several_people_in_the_room() {
        let order = [1, 2, 1, 0, 2, 1, 0, 2];
        let lines: Vec<Spoken> = order
            .iter()
            .enumerate()
            .map(|(k, v)| line(Me, *v, k))
            .collect();
        let mine = voice_of(0, 3);
        assert_eq!(
            settle(&lines, Some(&mine)),
            order
                .iter()
                .map(|v| match v {
                    1 => Who::Person(0),
                    2 => Who::Person(1),
                    _ => Who::Me,
                })
                .collect::<Vec<_>>()
        );
        // Nobody known: nobody is the user.
        assert!(!settle(&lines, None).contains(&Who::Me));
    }

    #[test]
    fn in_a_call_the_main_microphone_voice_is_the_user() {
        let lines = [
            line(Me, 0, 0),
            line(Them, 1, 1),
            line(Me, 0, 2),
            line(Them, 2, 3),
            line(Me, 3, 4),
            line(Them, 1, 5),
        ];
        assert_eq!(
            settle(&lines, None),
            vec![
                Who::Me,
                Who::Person(0),
                Who::Me,
                Who::Person(1),
                Who::Person(2),
                Who::Person(0)
            ]
        );
    }

    #[test]
    fn a_few_words_of_the_user_in_a_long_lecture() {
        let mut lines: Vec<Spoken> = (0..80).map(|k| line(Me, 1, k)).collect();
        lines[40] = line(Me, 0, 1);
        lines[40].duration_ms = 3_000;
        let who = settle(&lines, Some(&voice_of(0, 1)));
        assert_eq!(who[40], Who::Me);
        assert_eq!(who.iter().filter(|w| **w == Who::Person(0)).count(), 79);
    }

    #[test]
    fn files_keep_their_source() {
        let lines = [line(File, 1, 0), line(File, 2, 1)];
        assert_eq!(settle(&lines, None), vec![Who::Person(0), Who::Person(1)]);
        assert_eq!(Who::Person(0).stored(File), (File, Some(0)));
        assert_eq!(Who::Person(4).stored(Me), (Them, Some(4)));
        assert_eq!(Who::Me.stored(File), (Me, None));
        assert_eq!(Who::Unknown.stored(Them), (Them, None));
    }

    #[test]
    fn lines_without_a_voice_follow_the_previous_one() {
        let mut lines = vec![line(Me, 1, 0), line(Me, 2, 1), line(Me, 2, 2)];
        lines[2].embedding = None;
        let who = settle(&lines, Some(&voice_of(0, 0)));
        assert_eq!(who[2], who[1]);
        lines.iter_mut().for_each(|l| l.embedding = None);
        assert_eq!(settle(&lines, None), vec![Who::Me; 3]);
    }

    #[test]
    fn live_answers() {
        let mut live = Live::new(None);
        assert_eq!(live.who(&voice_of(0, 0), 6_000, Me), Who::Me);
        assert_eq!(live.who(&voice_of(1, 0), 6_000, Them), Who::Person(0));
        assert_eq!(live.who(&voice_of(2, 0), 6_000, Me), Who::Person(1));
        assert_eq!(live.who(&voice_of(0, 2), 6_000, Me), Who::Me);
        // Known voice: the teacher is never the user, not even first.
        let mut live = Live::new(Some(voice_of(0, 0)));
        assert_eq!(live.who(&voice_of(1, 0), 6_000, Me), Who::Person(0));
        assert_eq!(live.who(&voice_of(0, 1), 6_000, Me), Who::Me);
    }

    #[test]
    fn numbers_follow_their_person() {
        let mut lines = vec![line(Them, 1, 0), line(Them, 1, 1), line(Them, 2, 2)];
        lines[0].who = Who::Person(3);
        lines[1].who = Who::Person(3);
        lines[2].who = Who::Person(0);
        let settled = [Who::Person(0), Who::Person(0), Who::Person(1)];
        assert_eq!(
            moved_numbers(&lines, &settled),
            HashMap::from([(3, 0), (0, 1)])
        );
    }
}
