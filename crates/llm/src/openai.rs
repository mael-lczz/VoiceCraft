use std::sync::atomic::AtomicBool;

use serde::Deserialize;
use serde_json::json;

use crate::error::LlmError;
use crate::http::{agent, check, for_each_line, map_transport, normalize_base};
use crate::provider::{ChatRequest, Provider};

/// OpenAI-compatible endpoint (`{base}/chat/completions`, SSE streaming).
///
/// The base URL is used as given (include `/v1` if the server needs it).
#[derive(Debug, Clone)]
pub struct OpenAiCompatible {
    base_url: String,
    model: String,
    api_key: Option<String>,
    /// Some services reject a custom temperature on their newer models.
    send_temperature: bool,
}

/// One parsed line of an SSE stream.
#[derive(Debug, PartialEq, Eq)]
pub enum SseEvent {
    /// A text fragment.
    Chunk(String),
    /// The `[DONE]` marker.
    Done,
    /// Blank line, comment, other field or a delta without text.
    Skip,
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Choice {
    delta: Option<Delta>,
}

#[derive(Deserialize)]
struct Delta {
    content: Option<String>,
}

/// Parses one SSE line from `/chat/completions`.
pub fn parse_sse_line(line: &str) -> Result<SseEvent, LlmError> {
    let Some(data) = line.strip_prefix("data:") else {
        return Ok(SseEvent::Skip);
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Ok(SseEvent::Done);
    }
    if data.is_empty() {
        return Ok(SseEvent::Skip);
    }
    let chunk: Chunk =
        serde_json::from_str(data).map_err(|e| LlmError::BadResponse(e.to_string()))?;
    if let Some(err) = chunk.error {
        return Err(LlmError::BadResponse(err.to_string()));
    }
    let text = chunk
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.delta)
        .and_then(|d| d.content)
        .unwrap_or_default();
    Ok(if text.is_empty() {
        SseEvent::Skip
    } else {
        SseEvent::Chunk(text)
    })
}

impl OpenAiCompatible {
    /// Creates a client.
    pub fn new(base_url: &str, model: &str, api_key: Option<String>) -> Self {
        Self {
            base_url: normalize_base(base_url),
            model: model.to_owned(),
            api_key: api_key.filter(|k| !k.trim().is_empty()),
            send_temperature: true,
        }
    }

    /// Leaves the temperature to the service's default.
    pub fn without_temperature(mut self) -> Self {
        self.send_temperature = false;
        self
    }

    /// Lists the model ids the service offers (`GET {base}/models`).
    pub fn list_models(&self) -> Result<String, LlmError> {
        let mut request = agent().get(format!("{}/models", self.base_url));
        if let Some(key) = &self.api_key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let resp = request.call().map_err(map_transport)?;
        check(resp)?
            .read_to_string()
            .map_err(|e| LlmError::BadResponse(e.to_string()))
    }

    fn payload(&self, req: &ChatRequest) -> serde_json::Value {
        let mut body = json!({
            "model": self.model,
            "stream": true,
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.user },
            ],
        });
        if self.send_temperature {
            body["temperature"] = json!(req.temperature);
        }
        body
    }
}

impl Provider for OpenAiCompatible {
    fn complete(
        &self,
        req: &ChatRequest,
        on_chunk: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<String, LlmError> {
        let bytes = serde_json::to_vec(&self.payload(req))
            .map_err(|e| LlmError::BadResponse(e.to_string()))?;
        let mut request = agent()
            .post(format!("{}/chat/completions", self.base_url))
            .header("Content-Type", "application/json");
        if let Some(key) = &self.api_key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        let resp = request.send(&bytes[..]).map_err(map_transport)?;
        let mut body = check(resp)?;
        let mut answer = String::new();
        for_each_line(&mut body, cancel, |line| match parse_sse_line(line)? {
            SseEvent::Chunk(t) => {
                on_chunk(&t);
                answer.push_str(&t);
                Ok(true)
            }
            SseEvent::Skip => Ok(true),
            SseEvent::Done => Ok(false),
        })?;
        if answer.trim().is_empty() {
            return Err(LlmError::EmptyAnswer);
        }
        Ok(answer)
    }

    fn name(&self) -> &'static str {
        "openai-compatible"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sse() {
        assert_eq!(
            parse_sse_line(r#"data: {"choices":[{"delta":{"content":"Hi"}}]}"#).unwrap(),
            SseEvent::Chunk("Hi".into())
        );
        assert_eq!(parse_sse_line("data: [DONE]").unwrap(), SseEvent::Done);
        assert_eq!(parse_sse_line("").unwrap(), SseEvent::Skip);
        assert_eq!(parse_sse_line(": keep-alive").unwrap(), SseEvent::Skip);
        assert_eq!(
            parse_sse_line(r#"data: {"choices":[{"delta":{"role":"assistant"}}]}"#).unwrap(),
            SseEvent::Skip
        );
        assert_eq!(
            parse_sse_line(r#"data: {"choices":[]}"#).unwrap(),
            SseEvent::Skip
        );
    }

    #[test]
    fn sse_errors() {
        assert!(matches!(
            parse_sse_line("data: {oops"),
            Err(LlmError::BadResponse(_))
        ));
        assert!(matches!(
            parse_sse_line(r#"data: {"error":{"message":"boom"}}"#),
            Err(LlmError::BadResponse(_))
        ));
    }

    #[test]
    fn construction() {
        let p = OpenAiCompatible::new("https://api.x.com/v1/", "m", Some("  ".into()));
        assert_eq!(p.base_url, "https://api.x.com/v1");
        assert!(p.api_key.is_none());
        assert_eq!(p.payload(&ChatRequest::default())["stream"], true);
    }
}
