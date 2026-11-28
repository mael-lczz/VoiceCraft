//! Speaker identification for meetings: a worker thread owns the voice model and the
//! clustering of one meeting (or one file); the speech queue never waits for it. The model
//! (15 MB) downloads in the background the first time it is needed; without it, meetings
//! work as before, without the speaker split.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use cv_models::{Downloader, ModelSpec, ModelStatus, ModelStore, UreqSource};
use cv_transcription::speakers::{SpeakerClusters, SpeakerEmbedder};

use super::Services;

/// One download at a time, whatever starts it.
static DOWNLOADING: AtomicBool = AtomicBool::new(false);

/// Where the model is when it is fully installed. Otherwise starts a background download
/// (when the setting is on) and returns `None`.
fn installed_dir(sv: &Services) -> Option<PathBuf> {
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

struct Job {
    samples: Vec<f32>,
    duration_ms: u64,
    reply: Sender<Option<u32>>,
}

/// Handle to the speaker worker of one meeting. Dropping it stops the worker.
#[derive(Debug)]
pub struct SpeakerWorker {
    jobs: Sender<Job>,
}

impl SpeakerWorker {
    /// Starts the worker when the setting is on and the model is installed.
    pub fn start(sv: &Services) -> Option<Self> {
        if !sv.settings().meetings.identify_speakers {
            return None;
        }
        let dir = installed_dir(sv)?;
        let (jobs, rx) = unbounded::<Job>();
        thread::Builder::new()
            .name("cv-speakers".into())
            .spawn(move || work(&dir, &rx))
            .ok()?;
        Some(Self { jobs })
    }

    /// Asks which speaker (0-based) said this audio. The answer arrives later; `None` when
    /// the voice could not be told (short segment, model error).
    pub fn identify(&self, samples: Vec<f32>, duration_ms: u64) -> Receiver<Option<u32>> {
        let (reply, rx) = bounded(1);
        let _ = self.jobs.send(Job {
            samples,
            duration_ms,
            reply,
        });
        rx
    }
}

fn work(dir: &std::path::Path, jobs: &Receiver<Job>) {
    let mut embedder = SpeakerEmbedder::load(dir).ok();
    let mut clusters = SpeakerClusters::new();
    for job in jobs {
        let speaker = embedder
            .as_mut()
            .and_then(|e| e.embed(&job.samples).ok())
            .and_then(|emb| clusters.assign(&emb, job.duration_ms));
        let _ = job.reply.send(speaker);
    }
}
