//! The user's own voice, learnt from their dictations: the average of the voice embeddings
//! (numbers only, no audio), kept in one file on this Mac. It tells the user from the other
//! people the microphone hears during a meeting.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;

use crossbeam_channel::{Sender, bounded};
use cv_storage::diagnostic::log;
use cv_transcription::speakers::{SpeakerEmbedder, cosine};
use serde::{Deserialize, Serialize};

use super::{Services, speakers};

/// Dictations needed before the voice is used.
const ENOUGH: u32 = 3;
/// Dictations after which the average does not change any more.
const PLENTY: u32 = 40;
/// Shortest dictation worth learning from (samples at 16 kHz: 2.5 s).
const MIN_SAMPLES: usize = 40_000;
/// A dictation this unlike the voice already known is somebody else (or noise).
const OTHER: f32 = 0.4;
/// Version of the voice model the numbers come from.
const MODEL: u32 = 1;

/// What is known of the user's voice.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MyVoice {
    model: u32,
    count: u32,
    sum: Vec<f32>,
}

impl MyVoice {
    /// Reads the file (an unreadable one counts as nothing learnt).
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .filter(|v| v.model == MODEL && v.sum.iter().all(|x| x.is_finite()))
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) -> bool {
        serde_json::to_vec(self).is_ok_and(|b| std::fs::write(path, b).is_ok())
    }

    /// The voice, once enough was heard.
    pub fn embedding(&self) -> Option<&[f32]> {
        (self.count >= ENOUGH).then_some(self.sum.as_slice())
    }

    /// 0–1: how much is known (1: used in meetings).
    pub fn progress(&self) -> f32 {
        (self.count as f32 / ENOUGH as f32).min(1.0)
    }

    /// Adds a (unit) embedding. Returns whether anything changed.
    fn add(&mut self, embedding: &[f32]) -> bool {
        if self.count >= PLENTY {
            return false;
        }
        if self.count > 0 && self.sum.len() == embedding.len() {
            if cosine(&self.sum, embedding) < OTHER {
                // Wrong from the start (somebody else dictated first): begin again.
                if self.count == 1 {
                    self.sum = embedding.to_vec();
                    return true;
                }
                return false;
            }
            self.sum
                .iter_mut()
                .zip(embedding)
                .for_each(|(s, x)| *s += x);
        } else {
            self.sum = embedding.to_vec();
            self.count = 0;
        }
        self.model = MODEL;
        self.count += 1;
        true
    }
}

/// The user's voice, when it may be used and is known.
pub fn known(sv: &Services) -> Option<Vec<f32>> {
    if !sv.settings().meetings.learn_my_voice {
        return None;
    }
    MyVoice::load(&sv.paths.my_voice())
        .embedding()
        .map(<[f32]>::to_vec)
}

/// Shows the progress in the settings.
pub fn publish(sv: &Services) {
    let progress = MyVoice::load(&sv.paths.my_voice()).progress();
    sv.set_state(|s| s.my_voice = progress);
}

/// Erases what was learnt.
pub fn forget(sv: &Services) {
    let _ = std::fs::remove_file(sv.paths.my_voice());
    log("voice", "the user's voice was forgotten");
    publish(sv);
}

/// Learns from a dictation that gave text, in the background. Does nothing once the voice is
/// well known, when the setting is off or the voice model is not installed.
pub fn learn(sv: &Services, samples: Vec<f32>) {
    /// A dictation to learn from.
    type Job = (Services, Vec<f32>);
    static WORKER: OnceLock<Option<Sender<Job>>> = OnceLock::new();
    let settings = sv.settings().meetings;
    if !settings.learn_my_voice || !settings.identify_speakers || samples.len() < MIN_SAMPLES {
        return;
    }
    if MyVoice::load(&sv.paths.my_voice()).count >= PLENTY {
        return;
    }
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = bounded::<Job>(2);
        thread::Builder::new()
            .name("cv-voice".into())
            .spawn(move || {
                for (sv, samples) in rx {
                    if let Some(dir) = speakers::installed_dir(&sv) {
                        learn_now(&sv, &dir, &samples);
                    }
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(worker) = worker {
        // Busy with earlier dictations: this one is simply not used.
        let _ = worker.try_send((sv.clone(), samples));
    }
}

fn learn_now(sv: &Services, dir: &Path, samples: &[f32]) {
    let path: PathBuf = sv.paths.my_voice();
    let Ok(embedding) = SpeakerEmbedder::load(dir).and_then(|mut e| e.embed(samples)) else {
        return;
    };
    let mut voice = MyVoice::load(&path);
    let before = voice.progress();
    if voice.add(&embedding) && voice.save(&path) {
        if before < 1.0 && voice.progress() >= 1.0 {
            log("voice", "the user's voice is known");
        }
        publish(sv);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_is_known_after_a_few_dictations() {
        let mut v = MyVoice::default();
        assert!(v.embedding().is_none());
        assert!(v.add(&[1.0, 0.0]));
        assert!(v.add(&[0.9, 0.3]));
        assert!(v.embedding().is_none() && v.progress() < 1.0);
        // Somebody else dictates: not taken.
        assert!(!v.add(&[0.0, 1.0]));
        assert!(v.add(&[0.95, 0.1]));
        assert!(v.embedding().is_some());
        assert_eq!(v.progress(), 1.0);
        for _ in 0..100 {
            v.add(&[1.0, 0.0]);
        }
        assert_eq!(v.count, PLENTY);
    }

    #[test]
    fn a_wrong_first_dictation_is_replaced() {
        let mut v = MyVoice::default();
        v.add(&[0.0, 1.0]);
        assert!(v.add(&[1.0, 0.0]));
        assert_eq!((v.count, v.sum.clone()), (1, vec![1.0, 0.0]));
    }

    #[test]
    fn the_file_round_trips_and_other_models_are_ignored() {
        let tmp = tempfile::tempdir().expect("tmp");
        let path = tmp.path().join("v.json");
        let mut v = MyVoice::default();
        v.add(&[1.0, 0.0]);
        assert!(v.save(&path));
        assert_eq!(MyVoice::load(&path), v);
        v.model = 99;
        assert!(v.save(&path));
        assert_eq!(MyVoice::load(&path), MyVoice::default());
        std::fs::write(&path, b"???").expect("write");
        assert_eq!(MyVoice::load(&path), MyVoice::default());
    }
}
