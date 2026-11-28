use thiserror::Error;

/// Errors from AI providers. The UI maps each variant to a translated message; the `String`
/// fields carry the provider's own explanation, shown as a detail line.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LlmError {
    /// Connection or DNS failure.
    #[error("provider unreachable")]
    Offline,
    /// HTTP 401 or 403: missing, wrong or revoked key.
    #[error("authentication refused: {0}")]
    Auth(String),
    /// HTTP 402: no credit or billing not set up.
    #[error("billing problem: {0}")]
    Billing(String),
    /// HTTP 404, for example a wrong model name.
    #[error("endpoint or model not found: {0}")]
    NotFound(String),
    /// HTTP 429 (rate or spending limit).
    #[error("rate limited: {0}")]
    RateLimited(String),
    /// Any other HTTP error status.
    #[error("HTTP error {status}: {body_excerpt}")]
    Http { status: u16, body_excerpt: String },
    /// The model declined to answer.
    #[error("the model declined the request")]
    Refused,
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

/// Extracts the human-readable message from a provider error body (OpenAI, Mistral and
/// Anthropic shapes), or the start of the raw body.
pub fn provider_message(body: &str) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let found = parsed.as_ref().and_then(|v| {
        v.pointer("/error/message")
            .or_else(|| v.get("message"))
            .or_else(|| v.get("detail"))
            .or_else(|| v.get("error"))
            .and_then(|m| match m {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Array(a) => a
                    .first()
                    .and_then(|x| x.get("msg").and_then(|m| m.as_str()))
                    .map(str::to_owned),
                _ => None,
            })
    });
    found
        .unwrap_or_else(|| body.trim().to_owned())
        .chars()
        .take(240)
        .collect()
}

impl LlmError {
    /// Maps an HTTP error status and body to an error.
    pub fn from_status(status: u16, body: &str) -> Self {
        let msg = provider_message(body);
        match status {
            401 | 403 => Self::Auth(msg),
            402 => Self::Billing(msg),
            404 => Self::NotFound(msg),
            429 => Self::RateLimited(msg),
            _ => Self::Http {
                status,
                body_excerpt: msg,
            },
        }
    }

    /// The provider's own explanation, when there is one.
    pub fn detail(&self) -> Option<String> {
        match self {
            Self::Auth(m) | Self::Billing(m) | Self::NotFound(m) | Self::RateLimited(m) => {
                (!m.is_empty()).then(|| m.clone())
            }
            Self::Http {
                status,
                body_excerpt,
            } => Some(format!("HTTP {status} — {body_excerpt}")),
            Self::BadResponse(m) => Some(m.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping() {
        assert_eq!(
            LlmError::from_status(401, ""),
            LlmError::Auth(String::new())
        );
        assert!(matches!(LlmError::from_status(403, "x"), LlmError::Auth(_)));
        assert!(matches!(
            LlmError::from_status(402, ""),
            LlmError::Billing(_)
        ));
        assert!(matches!(
            LlmError::from_status(404, ""),
            LlmError::NotFound(_)
        ));
        assert!(matches!(
            LlmError::from_status(429, ""),
            LlmError::RateLimited(_)
        ));
        let long = "a".repeat(500);
        assert_eq!(
            LlmError::from_status(500, &long),
            LlmError::Http {
                status: 500,
                body_excerpt: "a".repeat(240)
            }
        );
    }

    #[test]
    fn provider_messages_are_extracted() {
        // OpenAI / Mistral style
        assert_eq!(
            provider_message(
                r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error"}}"#
            ),
            "Incorrect API key provided"
        );
        // Anthropic style
        assert_eq!(
            provider_message(
                r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#
            ),
            "invalid x-api-key"
        );
        // Mistral flat style and FastAPI-style detail list
        assert_eq!(
            provider_message(r#"{"message":"Unauthorized"}"#),
            "Unauthorized"
        );
        assert_eq!(
            provider_message(r#"{"detail":[{"msg":"field required"}]}"#),
            "field required"
        );
        assert_eq!(provider_message("plain text"), "plain text");
        assert_eq!(
            LlmError::from_status(401, r#"{"message":"Unauthorized"}"#)
                .detail()
                .as_deref(),
            Some("Unauthorized")
        );
    }
}
