//! Model lifecycle: check at startup, download on request, verify, load into the engine.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use cv_domain::app::{ModelFailure, ModelState};
use cv_models::{DownloadError, Downloader, ModelSpec, ModelStatus, ModelStore, UreqSource};

use super::Services;

const MB: u64 = 1_000_000;

fn failure(e: &DownloadError) -> ModelFailure {
    match e {
        DownloadError::Offline | DownloadError::Http { .. } => ModelFailure::Offline,
        DownloadError::DiskFull { needed, available } => ModelFailure::DiskFull {
            needed_mb: needed.div_ceil(MB),
            available_mb: available / MB,
        },
        DownloadError::HashMismatch { .. } => ModelFailure::Corrupted,
        DownloadError::Cancelled | DownloadError::Io(_) => ModelFailure::Other,
    }
}

/// Model controller (one download at a time).
#[derive(Debug, Clone)]
pub struct ModelController {
    store: ModelStore,
    cancel: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
}

impl ModelController {
    pub fn new(store: ModelStore) -> Self {
        Self {
            store,
            cancel: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Startup check: loads the model if installed, otherwise reports it missing.
    pub fn startup(&self, sv: &Services) {
        let spec = ModelSpec::parakeet_ultra();
        match self.store.status(spec) {
            ModelStatus::Installed => self.load(sv),
            ModelStatus::Partial { .. } | ModelStatus::Missing => {
                sv.set_state(|s| s.model = ModelState::Missing);
            }
        }
    }

    fn load(&self, sv: &Services) {
        let spec = ModelSpec::parakeet_ultra();
        let dir = self.store.dir(spec);
        let sv = sv.clone();
        let _ = thread::Builder::new()
            .name("cv-model-load".into())
            .spawn(move || {
                sv.set_state(|s| s.model = ModelState::Loading);
                let state = match sv.engine.load(dir) {
                    Ok(()) => ModelState::Ready,
                    Err(_) => ModelState::Failed(ModelFailure::LoadFailed),
                };
                sv.set_state(|s| s.model = state);
            });
    }

    /// Starts (or resumes) the download in the background.
    pub fn download(&self, sv: &Services) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        let this = self.clone();
        let sv = sv.clone();
        let _ = thread::Builder::new()
            .name("cv-model-download".into())
            .spawn(move || {
                let spec = ModelSpec::parakeet_ultra();
                let downloader =
                    Downloader::with_default_space(this.store.clone(), Arc::new(UreqSource::new()));
                let total = spec.total_size();
                sv.set_state(|s| {
                    s.model = ModelState::Downloading {
                        downloaded: 0,
                        total,
                    }
                });
                let result = downloader.download(spec, &this.cancel, &mut |p| {
                    sv.set_state(|s| {
                        s.model = ModelState::Downloading {
                            downloaded: p.downloaded,
                            total: p.total,
                        }
                    });
                });
                this.running.store(false, Ordering::SeqCst);
                match result {
                    Ok(()) => this.load(&sv),
                    Err(DownloadError::Cancelled) => {
                        sv.set_state(|s| s.model = ModelState::Missing)
                    }
                    Err(e) => sv.set_state(|s| s.model = ModelState::Failed(failure(&e))),
                }
            });
    }

    /// Asks a running download to stop (the partial file is kept for resume).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}
