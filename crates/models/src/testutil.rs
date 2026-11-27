//! Shared test helpers: fake spec and in-memory HTTP source.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor, Read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::error::TransportError;
use crate::http::{HttpResponse, HttpSource};
use crate::spec::{ModelFile, ModelSpec};
use crate::store::ModelStore;

/// Deterministic pseudo-random bytes.
fn bytes(seed: u8, len: usize) -> Vec<u8> {
    let mut x = u32::from(seed) + 12345;
    (0..len)
        .map(|_| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (x >> 16) as u8
        })
        .collect()
}

/// A two-file spec (sizes 700_000 and 1_000) plus the file contents.
pub fn fake_spec(revision: &str) -> (ModelSpec, Vec<Vec<u8>>) {
    let contents = vec![bytes(1, 700_000), bytes(2, 1_000)];
    let files = ["a/big.bin", "small.txt"]
        .iter()
        .zip(&contents)
        .map(|(p, c)| ModelFile {
            path: (*p).to_owned(),
            size: c.len() as u64,
            sha256: hex::encode(Sha256::digest(c)),
        })
        .collect();
    (ModelSpec::custom("fake", "o/r", revision, files), contents)
}

/// Writes all files and the marker as an installed model.
pub fn install_all(store: &ModelStore, spec: &ModelSpec, contents: &[Vec<u8>]) {
    let dir = store.dir(spec);
    for (f, c) in spec.files.iter().zip(contents) {
        let p = dir.join(&f.path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, c).unwrap();
    }
    fs::write(dir.join(".verified"), &spec.revision).unwrap();
}

/// In-memory server: url -> bytes, honours Range unless told otherwise.
#[derive(Default)]
pub struct FakeSource {
    pub files: HashMap<String, Vec<u8>>,
    pub requests: Mutex<Vec<(String, u64)>>,
    /// Cut the next response after this many body bytes.
    pub cut_after: Mutex<Option<u64>>,
    pub offline: AtomicBool,
    pub ignore_range: AtomicBool,
    pub status_override: Mutex<Option<u16>>,
}

impl FakeSource {
    pub fn serving(spec: &ModelSpec, contents: &[Vec<u8>]) -> Self {
        let files = spec
            .files
            .iter()
            .zip(contents)
            .map(|(f, c)| (spec.url(f), c.clone()))
            .collect();
        Self {
            files,
            ..Self::default()
        }
    }

    pub fn request_log(&self) -> Vec<(String, u64)> {
        self.requests.lock().unwrap().clone()
    }
}

impl HttpSource for FakeSource {
    fn get(&self, url: &str, start: u64) -> Result<HttpResponse, TransportError> {
        self.requests.lock().unwrap().push((url.to_owned(), start));
        if self.offline.load(Ordering::SeqCst) {
            return Err(TransportError::Offline);
        }
        if let Some(status) = *self.status_override.lock().unwrap() {
            return Ok(HttpResponse {
                status,
                body: Box::new(io::empty()),
            });
        }
        let data = self
            .files
            .get(url)
            .ok_or_else(|| TransportError::Other("404".into()))?;
        let honour = start > 0 && !self.ignore_range.load(Ordering::SeqCst);
        let (status, from) = if honour {
            (206, start as usize)
        } else {
            (200, 0)
        };
        let mut body = data[from..].to_vec();
        if let Some(n) = self.cut_after.lock().unwrap().take() {
            body.truncate(n as usize);
        }
        Ok(HttpResponse {
            status,
            body: Box::new(Cursor::new(body)) as Box<dyn Read + Send>,
        })
    }
}
