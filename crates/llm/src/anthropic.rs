//! Claude through the Anthropic Messages API (raw HTTP: there is no official Rust SDK).
//! Streams text with Server-Sent Events.

use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use crate::error::LlmError;
use crate::http::{agent, check, for_each_line, map_transport};
use crate::provider::{ChatRequest, Provider};

/// Anthropic API root.
pub const ANTHROPIC_BASE: &str = "https://api.anthropic.com/v1";
/// API version sent in `anthropic-version`.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";
/// Room for long meeting notes.
const MAX_TOKENS: u32 = 16_000;
/// Beta that lets the server retry a declined request on a fallback model.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// One parsed SSE `data:` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnthropicEvent {
    Text(String),
    Refused,
    Done,
    Skip,
}

/// Parses one line of the event stream (only `data:` lines carry content).
pub fn parse_anthropic_line(line: &str) -> Result<AnthropicEvent, LlmError> {
    let Some(data) = line.strip_prefix("data:") else {
        return Ok(AnthropicEvent::Skip);
    };
    let v: Value =
        serde_json::from_str(data.trim()).map_err(|e| LlmError::BadResponse(e.to_string()))?;
    match v.get("type").and_then(Value::as_str) {
        Some("content_block_delta") => Ok(match v.pointer("/delta/type").and_then(Value::as_str) {
            Some("text_delta") => AnthropicEvent::Text(
                v.pointer("/delta/text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            ),
            _ => AnthropicEvent::Skip, // thinking and other deltas are not shown
        }),
        Some("message_delta") => Ok(
            if v.pointer("/delta/stop_reason").and_then(Value::as_str) == Some("refusal") {
                AnthropicEvent::Refused
            } else {
                AnthropicEvent::Skip
            },
        ),
        Some("message_stop") => Ok(AnthropicEvent::Done),
        Some("error") => {
            let kind = v
                .pointer("/error/type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let msg = v
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or(kind)
                .to_owned();
            Err(match kind {
                "overloaded_error" => LlmError::Http {
                    status: 529,
                    body_excerpt: msg,
                },
                "rate_limit_error" => LlmError::RateLimited(msg),
                "authentication_error" | "permission_error" => LlmError::Auth(msg),
                "not_found_error" => LlmError::NotFound(msg),
                _ => LlmError::BadResponse(msg),
            })
        }
        _ => Ok(AnthropicEvent::Skip),
    }
}

/// Models for which the server-side refusal fallback is available.
fn supports_fallback(model: &str) -> bool {
    const MODELS: [&str; 5] = [
        "claude-fable-5-2",
        "claude-fable-5-1",
        "claude-opus-5-5",
        "claude-opus-5",
        "claude-sonnet-5-5",
    ];
    MODELS.contains(&model)
}

/// Claude client.
#[derive(Debug, Clone)]
pub struct Anthropic {
    model: String,
    api_key: Option<String>,
}

impl Anthropic {
    pub fn new(model: &str, api_key: Option<String>) -> Self {
        Self {
            model: model.trim().to_owned(),
            api_key: api_key.filter(|k| !k.trim().is_empty()),
        }
    }

    /// Payload of a summary request. No sampling parameters (rejected by current API
    /// versions); thinking is left to the model's default.
    pub(crate) fn payload(&self, req: &ChatRequest) -> Value {
        let mut body = json!({
            "model": self.model,
            "max_tokens": MAX_TOKENS,
            "stream": true,
            "system": req.system,
            "messages": [{ "role": "user", "content": req.user }],
        });
        if supports_fallback(&self.model) {
            body["fallbacks"] = json!("default");
        }
        body
    }

    /// Lists the models available to this key (newest first).
    pub fn list_models(&self) -> Result<Vec<String>, LlmError> {
        let key = self
            .api_key
            .as_deref()
            .ok_or_else(|| LlmError::Auth(String::new()))?;
        let resp = agent()
            .get(format!("{ANTHROPIC_BASE}/models?limit=100"))
            .header("x-api-key", key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .call()
            .map_err(map_transport)?;
        let text = check(resp)?
            .read_to_string()
            .map_err(|e| LlmError::BadResponse(e.to_string()))?;
        parse_model_ids(&text)
    }
}

/// Reads `data[].id` from a model list response.
pub fn parse_model_ids(text: &str) -> Result<Vec<String>, LlmError> {
    let v: Value = serde_json::from_str(text).map_err(|e| LlmError::BadResponse(e.to_string()))?;
    let list = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| LlmError::BadResponse("no data".into()))?;
    Ok(list
        .iter()
        .filter_map(|m| m.get("id").and_then(Value::as_str))
        .map(str::to_owned)
        .collect())
}

impl Provider for Anthropic {
    fn complete(
        &self,
        req: &ChatRequest,
        on_chunk: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<String, LlmError> {
        let key = self
            .api_key
            .as_deref()
            .ok_or_else(|| LlmError::Auth(String::new()))?;
        let payload = self.payload(req);
        let bytes =
            serde_json::to_vec(&payload).map_err(|e| LlmError::BadResponse(e.to_string()))?;
        let mut request = agent()
            .post(format!("{ANTHROPIC_BASE}/messages"))
            .header("content-type", "application/json")
            .header("x-api-key", key)
            .header("anthropic-version", ANTHROPIC_VERSION);
        if payload.get("fallbacks").is_some() {
            request = request.header("anthropic-beta", FALLBACK_BETA);
        }
        let resp = request.send(&bytes[..]).map_err(map_transport)?;
        let mut body = check(resp)?;
        let mut answer = String::new();
        let mut refused = false;
        for_each_line(&mut body, cancel, |line| {
            match parse_anthropic_line(line)? {
                AnthropicEvent::Text(t) => {
                    on_chunk(&t);
                    answer.push_str(&t);
                    Ok(true)
                }
                AnthropicEvent::Refused => {
                    refused = true;
                    Ok(true)
                }
                AnthropicEvent::Skip => Ok(true),
                AnthropicEvent::Done => Ok(false),
            }
        })?;
        if refused {
            return Err(LlmError::Refused);
        }
        if answer.trim().is_empty() {
            return Err(LlmError::EmptyAnswer);
        }
        Ok(answer)
    }

    fn name(&self) -> &'static str {
        "anthropic"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stream_events() {
        assert_eq!(
            parse_anthropic_line("event: content_block_delta").unwrap(),
            AnthropicEvent::Skip
        );
        assert_eq!(
            parse_anthropic_line(r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}"#).unwrap(),
            AnthropicEvent::Text("Hello".into())
        );
        assert_eq!(
            parse_anthropic_line(r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":""}}"#).unwrap(),
            AnthropicEvent::Skip
        );
        assert_eq!(
            parse_anthropic_line(
                r#"data: {"type":"message_delta","delta":{"stop_reason":"refusal"},"usage":{}}"#
            )
            .unwrap(),
            AnthropicEvent::Refused
        );
        assert_eq!(
            parse_anthropic_line(r#"data: {"type":"message_stop"}"#).unwrap(),
            AnthropicEvent::Done
        );
        assert!(matches!(
            parse_anthropic_line(
                r#"data: {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#
            ),
            Err(LlmError::Http { status: 529, .. })
        ));
    }

    #[test]
    fn payload_has_no_sampling_and_adds_fallback_for_current_models() {
        let req = ChatRequest {
            system: "s".into(),
            user: "u".into(),
            temperature: 0.2,
        };
        let p = Anthropic::new("claude-opus-5-5", Some("k".into())).payload(&req);
        assert!(p.get("temperature").is_none());
        assert_eq!(p["system"], "s");
        assert_eq!(p["messages"][0]["content"], "u");
        assert_eq!(p["fallbacks"], "default");
        let older = Anthropic::new("claude-haiku-4-5", Some("k".into())).payload(&req);
        assert!(older.get("fallbacks").is_none());
    }

    #[test]
    fn model_ids() {
        let ids = parse_model_ids(r#"{"data":[{"id":"claude-opus-5-5","display_name":"Claude Opus 5.5"},{"id":"claude-haiku-5-5"}],"has_more":false}"#).unwrap();
        assert_eq!(ids, ["claude-opus-5-5", "claude-haiku-5-5"]);
    }

    #[test]
    fn missing_key_is_an_auth_error() {
        let p = Anthropic::new("claude-opus-5-5", None);
        let req = ChatRequest::default();
        assert!(matches!(
            p.complete(&req, &mut |_| {}, &AtomicBool::new(false)),
            Err(LlmError::Auth(_))
        ));
    }
}
