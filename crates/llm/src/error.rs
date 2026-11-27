use thiserror::Error;

/// Errors from AI providers. The UI maps each variant to a translated message.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LlmError {
    /// Connection or DNS failure.
    #[error("provider unreachable")]
    Offline,
    /// HTTP 401 or 403.
    #[error("authentication refused")]
    Auth,
    /// HTTP 404, for example a wrong model name.
    #[error("endpoint or model not found")]
    NotFound,
    /// HTTP 429.
    #[error("rate limited")]
    RateLimited,
    /// Any other HTTP error status.
    #[error("HTTP error {status}: {body_excerpt}")]
    Http { status: u16, body_excerpt: String },
    /// The provider answered with something we cannot understand.
    #[error("bad response: {0}")]
    BadResponse(String),
    /// The caller cancelled the request.
    #[error("cancelled")]
    Cancelled,
    /// The provider returned no text.
    #[error("empty answer")]
    EmptyAnswer,
}

impl LlmError {
    /// Maps an HTTP error status and body to an error.
    pub fn from_status(status: u16, body: &str) -> Self {
        match status {
            401 | 403 => Self::Auth,
            404 => Self::NotFound,
            429 => Self::RateLimited,
            _ => Self::Http {
                status,
                body_excerpt: body.chars().take(200).collect(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping() {
        assert_eq!(LlmError::from_status(401, ""), LlmError::Auth);
        assert_eq!(LlmError::from_status(403, "x"), LlmError::Auth);
        assert_eq!(LlmError::from_status(404, ""), LlmError::NotFound);
        assert_eq!(LlmError::from_status(429, ""), LlmError::RateLimited);
        let long = "a".repeat(500);
        assert_eq!(
            LlmError::from_status(500, &long),
            LlmError::Http {
                status: 500,
                body_excerpt: "a".repeat(200)
            }
        );
    }
}
