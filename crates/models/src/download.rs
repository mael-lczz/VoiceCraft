use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::error::{DownloadError, TransportError, is_storage_full};
use crate::http::HttpSource;
use crate::spec::{ModelFile, ModelSpec};
use crate::store::{ModelStore, hash_into, part_path};

const CHUNK: usize = 64 * 1024;
const PROGRESS_STEP: u64 = 256 * 1024;

/// Free-space probe for the directory a model is written to.
pub type SpaceProbe = Box<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;

/// Download progress over the whole model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub downloaded: u64,
    pub total: u64,
    pub current_file: String,
}

/// Resumable, hash-checked model downloader.
pub struct Downloader {
    store: ModelStore,
    source: Arc<dyn HttpSource>,
    space: SpaceProbe,
}

impl fmt::Debug for Downloader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Downloader")
            .field("store", &self.store)
            .finish_non_exhaustive()
    }
}

/// Running state shared by the per-file steps.
struct Run<'a> {
    cancel: &'a AtomicBool,
    on_progress: &'a mut dyn FnMut(Progress),
    downloaded: u64,
    total: u64,
    last_reported: u64,
    needed: u64,
}

impl Run<'_> {
    fn report(&mut self, file: &str) {
        self.last_reported = self.downloaded;
        (self.on_progress)(Progress {
            downloaded: self.downloaded,
            total: self.total,
            current_file: file.to_owned(),
        });
    }
}

impl Downloader {
    /// Uses the real free-space probe (`fs4`).
    pub fn with_default_space(store: ModelStore, source: Arc<dyn HttpSource>) -> Self {
        Self::new(store, source, Box::new(|p| fs4::available_space(p)))
    }

    pub fn new(store: ModelStore, source: Arc<dyn HttpSource>, space: SpaceProbe) -> Self {
        Self {
            store,
            source,
            space,
        }
    }

    pub fn store(&self) -> &ModelStore {
        &self.store
    }

    /// Downloads every missing file, resuming `.part` files, then writes the marker.
    pub fn download(
        &self,
        spec: &ModelSpec,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<(), DownloadError> {
        let dir = self.store.dir(spec);
        fs::create_dir_all(&dir).map_err(|e| DownloadError::io(&e))?;
        let trusted = self.store.marker_valid(spec);

        // Pass 1: find what is already complete (hash it when no marker vouches for it).
        let mut todo: Vec<&ModelFile> = Vec::new();
        let mut present = 0u64;
        for f in &spec.files {
            let path = dir.join(&f.path);
            let complete = match fs::metadata(&path) {
                Ok(m) if m.len() == f.size => {
                    trusted || {
                        let mut h = Sha256::new();
                        hash_into(&path, &mut h, None).is_ok()
                            && hex::encode(h.finalize()) == f.sha256
                    }
                }
                _ => false,
            };
            if complete {
                present += f.size;
            } else {
                let _ = fs::remove_file(&path);
                let part = fs::metadata(part_path(&path)).map(|m| m.len()).unwrap_or(0);
                present += part.min(f.size);
                todo.push(f);
            }
        }

        let total = spec.total_size();
        let remaining = total - present;
        if remaining > 0 {
            let needed = remaining + remaining / 10;
            let available = (self.space)(&dir).map_err(|e| DownloadError::io(&e))?;
            if available < needed {
                return Err(DownloadError::DiskFull { needed, available });
            }
        }

        let mut run = Run {
            cancel,
            on_progress,
            downloaded: present,
            total,
            last_reported: present,
            needed: remaining + remaining / 10,
        };
        for f in todo {
            self.download_file(spec, f, &dir, &mut run)?;
        }

        self.store.write_marker(spec)?;
        self.store.remove_other_revisions(spec)
    }

    fn map_io(&self, e: &io::Error, dir: &Path, needed: u64) -> DownloadError {
        if is_storage_full(e) {
            let available = (self.space)(dir).unwrap_or(0);
            DownloadError::DiskFull { needed, available }
        } else {
            DownloadError::io(e)
        }
    }

    fn download_file(
        &self,
        spec: &ModelSpec,
        f: &ModelFile,
        dir: &Path,
        run: &mut Run<'_>,
    ) -> Result<(), DownloadError> {
        let path = dir.join(&f.path);
        let part = part_path(&path);
        let needed = run.needed;
        let io_err = |e: io::Error| self.map_io(&e, dir, needed);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io_err)?;
        }

        let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if have > f.size {
            fs::remove_file(&part).map_err(io_err)?;
            run.downloaded = run.downloaded.saturating_sub(have);
            run.last_reported = run.downloaded;
            have = 0;
        }
        let mut hasher = Sha256::new();
        if have > 0 {
            hash_into(&part, &mut hasher, Some(have)).map_err(io_err)?;
        }

        if have < f.size {
            let resp = self.source.get(&spec.url(f), have).map_err(|e| match e {
                TransportError::Offline => DownloadError::Offline,
                TransportError::Other(m) => DownloadError::Io(m),
            })?;
            let append = match resp.status {
                206 => true,
                200 => false,
                status => {
                    return Err(DownloadError::Http {
                        status,
                        path: f.path.clone(),
                    });
                }
            };
            if !append && have > 0 {
                // Server ignored Range: restart this file from scratch.
                run.downloaded = run.downloaded.saturating_sub(have);
                run.last_reported = run.downloaded;
                have = 0;
                hasher = Sha256::new();
            }
            let mut out = if append {
                OpenOptions::new().append(true).create(true).open(&part)
            } else {
                File::create(&part)
            }
            .map_err(io_err)?;
            let mut body = resp.body.take(f.size - have);
            let mut written = have;
            let mut buf = vec![0u8; CHUNK];
            while written < f.size {
                if run.cancel.load(Ordering::Relaxed) {
                    let _ = out.flush();
                    return Err(DownloadError::Cancelled);
                }
                // A failing or truncated stream is a dropped connection: resumable.
                let n = match body.read(&mut buf) {
                    Ok(0) | Err(_) => return Err(DownloadError::Offline),
                    Ok(n) => n,
                };
                out.write_all(&buf[..n]).map_err(io_err)?;
                hasher.update(&buf[..n]);
                written += n as u64;
                run.downloaded += n as u64;
                if run.downloaded.saturating_sub(run.last_reported) >= PROGRESS_STEP {
                    run.report(&f.path);
                }
            }
            out.sync_all().map_err(io_err)?;
        }

        if hex::encode(hasher.finalize()) != f.sha256 {
            let _ = fs::remove_file(&part);
            return Err(DownloadError::HashMismatch {
                path: f.path.clone(),
            });
        }
        fs::rename(&part, &path).map_err(io_err)?;
        run.report(&f.path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::ModelStatus;
    use crate::testutil::{FakeSource, fake_spec, install_all};

    struct Fixture {
        _tmp: tempfile::TempDir,
        store: ModelStore,
        spec: ModelSpec,
        contents: Vec<Vec<u8>>,
        source: Arc<FakeSource>,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let store = ModelStore::new(tmp.path().to_path_buf());
        let (spec, contents) = fake_spec("rev1");
        let source = Arc::new(FakeSource::serving(&spec, &contents));
        Fixture {
            _tmp: tmp,
            store,
            spec,
            contents,
            source,
        }
    }

    impl Fixture {
        fn downloader(&self, free: u64) -> Downloader {
            Downloader::new(
                self.store.clone(),
                self.source.clone(),
                Box::new(move |_| Ok(free)),
            )
        }

        fn run(&self, free: u64) -> Result<(), DownloadError> {
            self.downloader(free)
                .download(&self.spec, &AtomicBool::new(false), &mut |_| {})
        }
    }

    #[test]
    fn full_download_installs() {
        let fx = fixture();
        let mut last = None;
        fx.downloader(u64::MAX)
            .download(&fx.spec, &AtomicBool::new(false), &mut |p| last = Some(p))
            .unwrap();
        assert_eq!(fx.store.status(&fx.spec), ModelStatus::Installed);
        let p = last.unwrap();
        assert_eq!(p.downloaded, p.total);
        let got = fs::read(fx.store.dir(&fx.spec).join(&fx.spec.files[0].path)).unwrap();
        assert_eq!(got, fx.contents[0]);
    }

    #[test]
    fn wrong_hash_is_refused() {
        let mut fx = fixture();
        let mut bad = fx.contents[0].clone();
        bad[10] ^= 0xff;
        let url = fx.spec.url(&fx.spec.files[0]);
        Arc::get_mut(&mut fx.source).unwrap().files.insert(url, bad);
        let err = fx.run(u64::MAX).unwrap_err();
        assert_eq!(
            err,
            DownloadError::HashMismatch {
                path: fx.spec.files[0].path.clone()
            }
        );
        let path = fx.store.dir(&fx.spec).join(&fx.spec.files[0].path);
        assert!(!path.exists());
        assert!(!part_path(&path).exists());
        assert_ne!(fx.store.status(&fx.spec), ModelStatus::Installed);
    }

    #[test]
    fn resume_after_cut_uses_range() {
        let fx = fixture();
        *fx.source.cut_after.lock().unwrap() = Some(300_000);
        assert_eq!(fx.run(u64::MAX).unwrap_err(), DownloadError::Offline);
        let path = fx.store.dir(&fx.spec).join(&fx.spec.files[0].path);
        assert_eq!(fs::metadata(part_path(&path)).unwrap().len(), 300_000);

        fx.run(u64::MAX).unwrap();
        let log = fx.source.request_log();
        assert_eq!(log[0].1, 0);
        assert_eq!(log[1].1, 300_000);
        assert_eq!(fs::read(&path).unwrap(), fx.contents[0]);
        assert_eq!(fx.store.status(&fx.spec), ModelStatus::Installed);
    }

    #[test]
    fn installed_files_are_skipped() {
        let fx = fixture();
        install_all(&fx.store, &fx.spec, &fx.contents);
        fx.run(0).unwrap();
        assert!(fx.source.request_log().is_empty());
    }

    #[test]
    fn complete_files_without_marker_are_hashed_not_fetched() {
        let fx = fixture();
        install_all(&fx.store, &fx.spec, &fx.contents);
        let dir = fx.store.dir(&fx.spec);
        fs::remove_file(dir.join(".verified")).unwrap();
        // Corrupt the small file (same size): it must be refetched, the big one kept.
        let mut bad = fx.contents[1].clone();
        bad[0] ^= 1;
        fs::write(dir.join(&fx.spec.files[1].path), bad).unwrap();
        fx.run(u64::MAX).unwrap();
        let log = fx.source.request_log();
        assert_eq!(log.len(), 1);
        assert!(log[0].0.ends_with("small.txt"));
        assert_eq!(fx.store.status(&fx.spec), ModelStatus::Installed);
    }

    #[test]
    fn server_ignoring_range_restarts() {
        let fx = fixture();
        *fx.source.cut_after.lock().unwrap() = Some(300_000);
        let _ = fx.run(u64::MAX);
        fx.source.ignore_range.store(true, Ordering::SeqCst);
        fx.run(u64::MAX).unwrap();
        let path = fx.store.dir(&fx.spec).join(&fx.spec.files[0].path);
        assert_eq!(fs::read(path).unwrap(), fx.contents[0]);
        assert_eq!(fx.store.status(&fx.spec), ModelStatus::Installed);
    }

    #[test]
    fn disk_full_refuses_before_any_request() {
        let fx = fixture();
        let total = fx.spec.total_size();
        let err = fx.run(total).unwrap_err();
        assert_eq!(
            err,
            DownloadError::DiskFull {
                needed: total + total / 10,
                available: total
            }
        );
        assert!(fx.source.request_log().is_empty());
    }

    #[test]
    fn offline_maps_to_offline() {
        let fx = fixture();
        fx.source.offline.store(true, Ordering::SeqCst);
        assert_eq!(fx.run(u64::MAX).unwrap_err(), DownloadError::Offline);
    }

    #[test]
    fn http_error_status_is_reported() {
        let fx = fixture();
        *fx.source.status_override.lock().unwrap() = Some(503);
        assert_eq!(
            fx.run(u64::MAX).unwrap_err(),
            DownloadError::Http {
                status: 503,
                path: fx.spec.files[0].path.clone()
            }
        );
    }

    #[test]
    fn cancel_keeps_part() {
        let fx = fixture();
        let cancel = AtomicBool::new(false);
        let err = fx
            .downloader(u64::MAX)
            .download(&fx.spec, &cancel, &mut |_| {
                cancel.store(true, Ordering::SeqCst)
            })
            .unwrap_err();
        assert_eq!(err, DownloadError::Cancelled);
        let path = fx.store.dir(&fx.spec).join(&fx.spec.files[0].path);
        let len = fs::metadata(part_path(&path)).unwrap().len();
        assert!(len > 0 && len < fx.spec.files[0].size);
        assert!(matches!(
            fx.store.status(&fx.spec),
            ModelStatus::Partial { .. }
        ));
    }

    #[test]
    fn success_removes_old_revisions() {
        let fx = fixture();
        let (old, old_contents) = fake_spec("old");
        install_all(&fx.store, &old, &old_contents);
        fx.run(u64::MAX).unwrap();
        assert!(!fx.store.dir(&old).exists());
        assert!(fx.store.dir(&fx.spec).exists());
    }

    #[test]
    fn storage_full_io_error_maps_to_disk_full() {
        let fx = fixture();
        let d = fx.downloader(7);
        let e = io::Error::from_raw_os_error(28);
        assert_eq!(
            d.map_io(&e, Path::new("."), 100),
            DownloadError::DiskFull {
                needed: 100,
                available: 7
            }
        );
    }
}
