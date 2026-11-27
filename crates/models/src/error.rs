use std::io;

/// Typed download/verification failures; the UI maps each to a localized message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DownloadError {
    #[error("offline")]
    Offline,
    #[error("disk full: need {needed} bytes, {available} available")]
    DiskFull { needed: u64, available: u64 },
    #[error("hash mismatch for {path}")]
    HashMismatch { path: String },
    #[error("http status {status} for {path}")]
    Http { status: u16, path: String },
    #[error("cancelled")]
    Cancelled,
    #[error("io error: {0}")]
    Io(String),
}

impl DownloadError {
    pub(crate) fn io(e: &io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// Transport-level failure before an HTTP response exists.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("offline")]
    Offline,
    #[error("transport error: {0}")]
    Other(String),
}

/// True when the error means the disk is full.
pub(crate) fn is_storage_full(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::StorageFull || e.raw_os_error() == Some(28)
}
