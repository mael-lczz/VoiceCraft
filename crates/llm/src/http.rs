//! Thin HTTP helpers shared by the providers. All parsing lives in pure functions elsewhere.

use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::error::LlmError;

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(600)))
        .build()
        .into()
}

/// Removes trailing slashes. The caller's path (with or without `/v1`) is kept as given.
pub(crate) fn normalize_base(base: &str) -> String {
    base.trim().trim_end_matches('/').to_owned()
}

pub(crate) fn map_transport(e: ureq::Error) -> LlmError {
    match e {
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::Io(_)
        | ureq::Error::Timeout(_) => LlmError::Offline,
        other => LlmError::BadResponse(other.to_string()),
    }
}

/// Turns a response into its body reader, or an error for non-2xx statuses.
pub(crate) fn check(mut resp: ureq::http::Response<ureq::Body>) -> Result<ureq::Body, LlmError> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(std::mem::replace(resp.body_mut(), empty_body()));
    }
    let mut text = String::new();
    let _ = resp
        .body_mut()
        .as_reader()
        .take(2048)
        .read_to_string(&mut text);
    Err(LlmError::from_status(status, &text))
}

fn empty_body() -> ureq::Body {
    ureq::Body::builder().data(Vec::<u8>::new())
}

/// Calls `on_line` for each line of the body, checking `cancel` between lines.
pub(crate) fn for_each_line(
    body: &mut ureq::Body,
    cancel: &AtomicBool,
    mut on_line: impl FnMut(&str) -> Result<bool, LlmError>,
) -> Result<(), LlmError> {
    let mut reader = BufReader::new(body.as_reader());
    let mut line = String::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(LlmError::Cancelled);
        }
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| LlmError::BadResponse(e.to_string()))?;
        if n == 0 {
            return Ok(());
        }
        if !on_line(line.trim_end_matches(['\r', '\n']))? {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_normalisation() {
        assert_eq!(normalize_base("http://h:1/"), "http://h:1");
        assert_eq!(
            normalize_base(" https://api.x.com/v1// "),
            "https://api.x.com/v1"
        );
        assert_eq!(
            normalize_base("https://api.x.com/v1"),
            "https://api.x.com/v1"
        );
    }
}
