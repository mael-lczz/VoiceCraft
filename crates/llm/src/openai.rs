use std::sync::atomic::AtomicBool;

use serde::Deserialize;
use serde_json::json;

use crate::error::LlmError;
use crate::http::{agent, check, for_each_line, map_transport, normalize_base};
use crate::provider::{ChatRequest, Provider};
use crate::think::ThinkFilter;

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
    /// Usually a string. Reasoning models of Mistral (Magistral, Large 4…) send a list of
    /// blocks instead: `[{"type":"thinking","thinking":[…]}, {"type":"text","text":"…"}]`.
    content: Option<serde_json::Value>,
}

/// The answer text of a `delta.content`: the string as is, or for a list of blocks the text of
/// the `"text"` blocks only (reasoning blocks are left out).
fn content_text(content: serde_json::Value) -> String {
    use serde_json::Value;
    match content {
        Value::String(s) => s,
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect(),
        _ => String::new(),
    }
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
        .map(content_text)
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
        let mut think = ThinkFilter::default();
        let mut add = |t: String| {
            if !t.is_empty() {
                on_chunk(&t);
                answer.push_str(&t);
            }
        };
        for_each_line(&mut body, cancel, |line| match parse_sse_line(line)? {
            SseEvent::Chunk(t) => {
                add(think.push(&t));
                Ok(true)
            }
            SseEvent::Skip => Ok(true),
            SseEvent::Done => Ok(false),
        })?;
        add(think.finish());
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
    fn reads_reasoning_models_of_mistral() {
        // Pieces as sent by mistral-large-4 (reasoning): content is a list of blocks.
        let thinking = r#"data: {"id":"9f1c","object":"chat.completion.chunk","created":1764931200,"model":"mistral-large-4","choices":[{"index":0,"delta":{"role":"assistant","content":[{"type":"thinking","thinking":[{"type":"text","text":"L'utilisateur veut un résumé."}]}]},"finish_reason":null}]}"#;
        let answer = r#"data: {"id":"9f1c","object":"chat.completion.chunk","created":1764931200,"model":"mistral-large-4","choices":[{"index":0,"delta":{"content":[{"type":"text","text":"Résumé :"}]},"finish_reason":null}]}"#;
        let both = r#"data: {"choices":[{"index":0,"delta":{"content":[{"type":"thinking","thinking":[{"type":"text","text":"…"}]},{"type":"text","text":"Bon"},{"type":"text","text":"jour"}]}}]}"#;
        let empty =
            r#"data: {"choices":[{"index":0,"delta":{"content":null},"finish_reason":"stop"}]}"#;
        assert_eq!(parse_sse_line(thinking).unwrap(), SseEvent::Skip);
        assert_eq!(
            parse_sse_line(answer).unwrap(),
            SseEvent::Chunk("Résumé :".into())
        );
        assert_eq!(
            parse_sse_line(both).unwrap(),
            SseEvent::Chunk("Bonjour".into())
        );
        assert_eq!(parse_sse_line(empty).unwrap(), SseEvent::Skip);
        // The usual string form still works.
        assert_eq!(
            parse_sse_line(r#"data: {"choices":[{"delta":{"content":"Salut"}}]}"#).unwrap(),
            SseEvent::Chunk("Salut".into())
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
