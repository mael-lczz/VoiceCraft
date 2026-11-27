//! cv-models: pinned model catalog, verified storage and resumable download.
#![forbid(unsafe_code)]

mod download;
mod error;
mod http;
mod spec;
mod store;
#[cfg(test)]
mod testutil;

pub use download::{Downloader, Progress, SpaceProbe};
pub use error::{DownloadError, TransportError};
pub use http::{HttpResponse, HttpSource, UreqSource};
pub use spec::{ModelFile, ModelSpec};
pub use store::{ModelStatus, ModelStore};
