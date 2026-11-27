//! The transcription engine thread: owns the Core ML models, serves jobs by priority.

use std::path::PathBuf;
use std::thread;

use crossbeam_channel::{Receiver, Sender, bounded, select_biased, unbounded};
use cv_domain::{Activity, ActivityKind};
use cv_transcription::long::transcribe_long;
use cv_transcription::parakeet::Parakeet;
use cv_transcription::tokenizer::Word;

/// Result of a transcription job.
pub type TranscribeResult = Result<Vec<Word>, String>;

enum Job {
    Load {
        dir: PathBuf,
        reply: Sender<Result<(), String>>,
    },
    Transcribe {
        samples: Vec<f32>,
        reply: Sender<TranscribeResult>,
    },
}

/// Job priority: dictation goes before meeting segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Dictation,
    Background,
}

/// Handle to the engine thread.
#[derive(Debug, Clone)]
pub struct Engine {
    high: Sender<Job>,
    low: Sender<Job>,
}

impl Engine {
    /// Starts the engine thread (no model loaded yet).
    pub fn spawn(activity: Activity) -> anyhow::Result<Self> {
        let (high, high_rx) = unbounded::<Job>();
        let (low, low_rx) = unbounded::<Job>();
        thread::Builder::new()
            .name("cv-engine".into())
            .spawn(move || run(&high_rx, &low_rx, &activity))?;
        Ok(Self { high, low })
    }

    /// Loads Parakeet Ultra from `dir` and warms it up. Blocks until done.
    pub fn load(&self, dir: PathBuf) -> Result<(), String> {
        let (reply, rx) = bounded(1);
        self.high
            .send(Job::Load { dir, reply })
            .map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?
    }

    /// Queues a transcription of 16 kHz mono audio; the result arrives on the receiver.
    pub fn transcribe(&self, samples: Vec<f32>, priority: Priority) -> Receiver<TranscribeResult> {
        let (reply, rx) = bounded(1);
        let queue = match priority {
            Priority::Dictation => &self.high,
            Priority::Background => &self.low,
        };
        if let Err(e) = queue.send(Job::Transcribe { samples, reply }) {
            let (tx, rx2) = bounded(1);
            let _ = tx.send(Err(e.to_string()));
            return rx2;
        }
        rx
    }
}

fn run(high: &Receiver<Job>, low: &Receiver<Job>, activity: &Activity) {
    let mut model: Option<Parakeet> = None;
    loop {
        let job = select_biased! {
            recv(high) -> j => j,
            recv(low) -> j => j,
        };
        let Ok(job) = job else { return };
        match job {
            Job::Load { dir, reply } => {
                let result = Parakeet::load(&dir)
                    .map_err(|e| e.to_string())
                    .and_then(|mut p| {
                        // Warm-up: the first prediction compiles the graph for the Neural Engine.
                        p.transcribe_window(&[0.0; 16_000], 0)
                            .map_err(|e| e.to_string())?;
                        model = Some(p);
                        Ok(())
                    });
                let _ = reply.send(result);
            }
            Job::Transcribe { samples, reply } => {
                let _busy = activity.begin(ActivityKind::Transcribing);
                let result = match model.as_mut() {
                    Some(p) => transcribe_long(p, &samples).map_err(|e| e.to_string()),
                    None => Err("model not loaded".to_owned()),
                };
                let _ = reply.send(result);
            }
        }
    }
}
