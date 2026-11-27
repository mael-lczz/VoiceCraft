use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::download::Progress;
use crate::error::DownloadError;
use crate::spec::ModelSpec;

const MARKER: &str = ".verified";

/// Install state of a model on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStatus {
    Installed,
    Partial { bytes_present: u64, total: u64 },
    Missing,
}

/// Layout of installed models under the models root.
#[derive(Debug, Clone)]
pub struct ModelStore {
    root: PathBuf,
}

impl ModelStore {
    pub fn new(models_root: PathBuf) -> Self {
        Self { root: models_root }
    }

    /// `<root>/<id>/<revision>/`
    pub fn dir(&self, spec: &ModelSpec) -> PathBuf {
        self.root.join(spec.id).join(&spec.revision)
    }

    pub(crate) fn marker_valid(&self, spec: &ModelSpec) -> bool {
        fs::read_to_string(self.dir(spec).join(MARKER))
            .map(|s| s.trim() == spec.revision)
            .unwrap_or(false)
    }

    pub(crate) fn write_marker(&self, spec: &ModelSpec) -> Result<(), DownloadError> {
        fs::write(self.dir(spec).join(MARKER), &spec.revision).map_err(|e| DownloadError::io(&e))
    }

    /// Fast check (marker + file sizes, no hashing).
    pub fn status(&self, spec: &ModelSpec) -> ModelStatus {
        let dir = self.dir(spec);
        let mut present = 0u64;
        let mut all = true;
        for f in &spec.files {
            let path = dir.join(&f.path);
            match fs::metadata(&path) {
                Ok(m) if m.len() == f.size => present += f.size,
                _ => {
                    all = false;
                    let part = fs::metadata(part_path(&path)).map(|m| m.len()).unwrap_or(0);
                    present += part.min(f.size);
                }
            }
        }
        if all && self.marker_valid(spec) {
            ModelStatus::Installed
        } else if present == 0 {
            ModelStatus::Missing
        } else {
            ModelStatus::Partial {
                bytes_present: present,
                total: spec.total_size(),
            }
        }
    }

    /// Hashes every file; writes the marker on success, deletes a bad file on mismatch.
    pub fn verify(
        &self,
        spec: &ModelSpec,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), DownloadError> {
        let dir = self.dir(spec);
        let total = spec.total_size();
        let mut done = 0u64;
        for f in &spec.files {
            let path = dir.join(&f.path);
            let mut hasher = Sha256::new();
            hash_into(&path, &mut hasher, None)
                .map_err(|e| DownloadError::Io(format!("{}: {e}", f.path)))?;
            if hex::encode(hasher.finalize()) != f.sha256 {
                let _ = fs::remove_file(&path);
                let _ = fs::remove_file(dir.join(MARKER));
                return Err(DownloadError::HashMismatch {
                    path: f.path.clone(),
                });
            }
            done += f.size;
            progress(Progress {
                downloaded: done,
                total,
                current_file: f.path.clone(),
            });
        }
        self.write_marker(spec)
    }

    /// Deletes other revision folders of the same model id (never the current one).
    pub fn remove_other_revisions(&self, spec: &ModelSpec) -> Result<(), DownloadError> {
        let entries = match fs::read_dir(self.root.join(spec.id)) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(DownloadError::io(&e)),
        };
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && entry.file_name().to_string_lossy() != spec.revision {
                fs::remove_dir_all(entry.path()).map_err(|e| DownloadError::io(&e))?;
            }
        }
        Ok(())
    }
}

pub(crate) fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// Feeds a file (optionally only its first `limit` bytes) into `hasher`.
pub(crate) fn hash_into(path: &Path, hasher: &mut Sha256, limit: Option<u64>) -> io::Result<()> {
    let file = File::open(path)?;
    let mut reader: Box<dyn Read> = match limit {
        Some(n) => Box::new(file.take(n)),
        None => Box::new(file),
    };
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        hasher.update(&buf[..n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{fake_spec, install_all};

    #[test]
    fn status_missing_partial_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ModelStore::new(tmp.path().to_path_buf());
        let (spec, contents) = fake_spec("rev1");
        assert_eq!(store.status(&spec), ModelStatus::Missing);

        let dir = store.dir(&spec);
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(dir.join("a")).unwrap();
        fs::write(dir.join(&spec.files[0].path), &contents[0]).unwrap();
        assert_eq!(
            store.status(&spec),
            ModelStatus::Partial {
                bytes_present: spec.files[0].size,
                total: spec.total_size()
            }
        );

        install_all(&store, &spec, &contents);
        assert_eq!(store.status(&spec), ModelStatus::Installed);
    }

    #[test]
    fn installed_needs_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ModelStore::new(tmp.path().to_path_buf());
        let (spec, contents) = fake_spec("rev1");
        install_all(&store, &spec, &contents);
        fs::remove_file(store.dir(&spec).join(MARKER)).unwrap();
        assert!(matches!(store.status(&spec), ModelStatus::Partial { .. }));
        store.verify(&spec, &mut |_| {}).unwrap();
        assert_eq!(store.status(&spec), ModelStatus::Installed);
    }

    #[test]
    fn verify_deletes_corrupt_file() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ModelStore::new(tmp.path().to_path_buf());
        let (spec, contents) = fake_spec("rev1");
        install_all(&store, &spec, &contents);
        let bad = store.dir(&spec).join(&spec.files[1].path);
        let mut data = contents[1].clone();
        data[0] ^= 1;
        fs::write(&bad, data).unwrap();
        let err = store.verify(&spec, &mut |_| {}).unwrap_err();
        assert_eq!(
            err,
            DownloadError::HashMismatch {
                path: spec.files[1].path.clone()
            }
        );
        assert!(!bad.exists());
    }

    #[test]
    fn remove_other_revisions_keeps_current() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ModelStore::new(tmp.path().to_path_buf());
        let (spec, _) = fake_spec("new");
        let (old, _) = fake_spec("old");
        fs::create_dir_all(store.dir(&spec)).unwrap();
        fs::create_dir_all(store.dir(&old)).unwrap();
        let other = tmp.path().join("other-model").join("x");
        fs::create_dir_all(&other).unwrap();
        store.remove_other_revisions(&spec).unwrap();
        assert!(store.dir(&spec).exists());
        assert!(!store.dir(&old).exists());
        assert!(other.exists());
    }

    #[test]
    #[ignore = "needs the real model on disk"]
    fn verify_real_model() {
        let home = std::env::var("HOME").unwrap();
        let root = PathBuf::from(home).join("Library/Application Support/CraftVoice/models");
        let store = ModelStore::new(root);
        let spec = ModelSpec::parakeet_ultra();
        store.verify(spec, &mut |_| {}).unwrap();
        assert_eq!(store.status(spec), ModelStatus::Installed);
    }
}
