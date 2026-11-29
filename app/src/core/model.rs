//! Model lifecycle: check at startup, download on request, verify, load into the engine.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use cv_domain::TranscriptionModel;
use cv_domain::app::{CatalogDownload, ModelFailure, ModelState};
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

/// Catalog spec of a speech model.
pub fn spec_of(model: TranscriptionModel) -> &'static ModelSpec {
    ModelSpec::by_id(model.id()).unwrap_or_else(ModelSpec::parakeet_ultra)
}

/// Spec of the model chosen in the settings.
fn active_spec(sv: &Services) -> &'static ModelSpec {
    spec_of(sv.settings().transcription_model)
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

    /// Publishes which catalog models are fully downloaded.
    fn refresh_installed(&self, sv: &Services) {
        let installed: Vec<TranscriptionModel> = TranscriptionModel::ALL
            .into_iter()
            .filter(|m| self.store.status(spec_of(*m)) == ModelStatus::Installed)
            .collect();
        sv.set_state(|s| s.installed_models = installed);
    }

    /// Startup check (also used after the model setting changed): loads the chosen model if
    /// installed, otherwise reports it missing.
    pub fn startup(&self, sv: &Services) {
        self.refresh_installed(sv);
        let spec = active_spec(sv);
        match self.store.status(spec) {
            ModelStatus::Installed => self.load(sv),
            ModelStatus::Partial { .. } | ModelStatus::Missing => {
                sv.set_state(|s| s.model = ModelState::Missing);
            }
        }
    }

    fn load(&self, sv: &Services) {
        let spec = active_spec(sv);
        let dir = self.store.dir(spec);
        let sv = sv.clone();
        let _ = thread::Builder::new()
            .name("cv-model-load".into())
            .spawn(move || {
                sv.set_state(|s| s.model = ModelState::Loading);
                let state = match sv.engine.load(dir) {
                    Ok(()) => {
                        cv_storage::diagnostic::log("model", &format!("{} ready", spec.id));
                        ModelState::Ready
                    }
                    Err(e) => {
                        cv_storage::diagnostic::log(
                            "model",
                            &format!("{} could not be loaded: {e}", spec.id),
                        );
                        ModelState::Failed(ModelFailure::LoadFailed)
                    }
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
                let spec = active_spec(&sv);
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
                    Ok(()) => {
                        this.refresh_installed(&sv);
                        this.load(&sv);
                    }
                    Err(DownloadError::Cancelled) => {
                        sv.set_state(|s| s.model = ModelState::Missing)
                    }
                    Err(e) => sv.set_state(|s| s.model = ModelState::Failed(failure(&e))),
                }
            });
    }

    /// Downloads another catalog model in the background; the model in use keeps working.
    pub fn download_other(&self, sv: &Services, model: TranscriptionModel) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        let this = self.clone();
        let sv = sv.clone();
        let _ = thread::Builder::new()
            .name("cv-model-catalog".into())
            .spawn(move || {
                let spec = spec_of(model);
                let downloader =
                    Downloader::with_default_space(this.store.clone(), Arc::new(UreqSource::new()));
                let total = spec.total_size();
                let publish = |downloaded: u64, total: u64, failure: Option<ModelFailure>| {
                    sv.set_state(|s| {
                        s.catalog_download = Some(CatalogDownload {
                            model,
                            downloaded,
                            total,
                            failure,
                        })
                    });
                };
                publish(0, total, None);
                let result = downloader.download(spec, &this.cancel, &mut |p| {
                    publish(p.downloaded, p.total, None);
                });
                this.running.store(false, Ordering::SeqCst);
                match result {
                    Ok(()) => {
                        sv.set_state(|s| s.catalog_download = None);
                        this.refresh_installed(&sv);
                    }
                    Err(DownloadError::Cancelled) => sv.set_state(|s| s.catalog_download = None),
                    Err(e) => publish(0, total, Some(failure(&e))),
                }
            });
    }

    /// Deletes a downloaded model that is not in use.
    /// Uninstalls a model. When it is the one in use (the UI only allows that if it is the
    /// last one), dictation and meetings wait until a model is installed again.
    pub fn delete(&self, sv: &Services, model: TranscriptionModel) {
        let spec = spec_of(model);
        if let Some(folder) = self.store.dir(spec).parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
        if model == sv.settings().transcription_model {
            sv.set_state(|s| s.model = ModelState::Missing);
        }
        self.refresh_installed(sv);
    }

    /// Asks a running download to stop (the partial file is kept for resume).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}
