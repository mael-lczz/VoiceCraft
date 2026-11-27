use std::fmt;
use std::io::Read;
use std::time::Duration;

use crate::error::TransportError;

/// An HTTP response: status code and streaming body.
pub struct HttpResponse {
    pub status: u16,
    pub body: Box<dyn Read + Send>,
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Transport abstraction so the downloader can be tested without a network.
pub trait HttpSource: Send + Sync {
    /// GET `url`, asking for bytes from `start` when `start > 0`.
    /// Status 206 means the range was honoured; 200 means a full body.
    fn get(&self, url: &str, start: u64) -> Result<HttpResponse, TransportError>;
}

/// `ureq`-based source (the only network path of this crate).
#[derive(Debug, Clone)]
pub struct UreqSource {
    agent: ureq::Agent,
}

impl Default for UreqSource {
    fn default() -> Self {
        Self::new()
    }
}

impl UreqSource {
    pub fn new() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .user_agent(concat!("CraftVoice/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .max_redirects(10)
            .build()
            .into();
        Self { agent }
    }
}

impl HttpSource for UreqSource {
    fn get(&self, url: &str, start: u64) -> Result<HttpResponse, TransportError> {
        let mut req = self.agent.get(url);
        if start > 0 {
            req = req.header("Range", format!("bytes={start}-"));
        }
        let resp = req.call().map_err(map_error)?;
        let status = resp.status().as_u16();
        Ok(HttpResponse {
            status,
            body: Box::new(resp.into_body().into_reader()),
        })
    }
}

fn map_error(e: ureq::Error) -> TransportError {
    use ureq::Error as E;
    match e {
        E::HostNotFound | E::ConnectionFailed | E::Io(_) | E::Timeout(_) | E::Rustls(_) => {
            TransportError::Offline
        }
        other => TransportError::Other(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_errors_map_to_offline() {
        assert_eq!(
            map_error(ureq::Error::HostNotFound),
            TransportError::Offline
        );
        assert_eq!(
            map_error(ureq::Error::ConnectionFailed),
            TransportError::Offline
        );
        assert!(matches!(
            map_error(ureq::Error::BadUri("x".into())),
            TransportError::Other(_)
        ));
    }
}
