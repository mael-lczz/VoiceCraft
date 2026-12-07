use std::sync::atomic::AtomicBool;

use serde::Deserialize;
use serde_json::json;

use crate::error::LlmError;
use crate::http::{agent, check, for_each_line, map_transport, normalize_base};
use crate::provider::{ChatRequest, Provider};
use crate::think::ThinkFilter;

/// Context window requested from Ollama.
const NUM_CTX: u32 = 8192;

/// Ollama server (`/api/chat`, NDJSON streaming).
#[derive(Debug, Clone)]
pub struct Ollama {
    base_url: String,
    model: String,
}

/// One parsed line of an Ollama stream.
#[derive(Debug, PartialEq, Eq)]
pub struct OllamaEvent {
    /// Text fragment (possibly empty).
    pub content: String,
    /// True on the last line.
    pub done: bool,
}

#[derive(Deserialize)]
struct Line {
    message: Option<Msg>,
    #[serde(default)]
    done: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Msg {
    #[serde(default)]
    content: String,
}

/// Parses one NDJSON line from `/api/chat`.
pub fn parse_ollama_line(line: &str) -> Result<OllamaEvent, LlmError> {
    let parsed: Line =
        serde_json::from_str(line).map_err(|e| LlmError::BadResponse(e.to_string()))?;
    if let Some(err) = parsed.error {
        return Err(LlmError::BadResponse(err));
    }
    Ok(OllamaEvent {
        content: parsed.message.map(|m| m.content).unwrap_or_default(),
        done: parsed.done,
    })
}

/// Parses the body of `/api/tags` into model names.
fn parse_tags(body: &str) -> Result<Vec<String>, LlmError> {
    #[derive(Deserialize)]
    struct Tags {
        #[serde(default)]
        models: Vec<Model>,
    }
    #[derive(Deserialize)]
    struct Model {
        name: String,
    }
    let tags: Tags =
        serde_json::from_str(body).map_err(|e| LlmError::BadResponse(e.to_string()))?;
    Ok(tags.models.into_iter().map(|m| m.name).collect())
}

impl Ollama {
    /// Creates a client. The base URL looks like `http://127.0.0.1:11434`.
    pub fn new(base_url: &str, model: &str) -> Self {
        Self {
            base_url: normalize_base(base_url),
            model: model.to_owned(),
        }
    }

    /// Lists installed models.
    pub fn list_models(&self) -> Result<Vec<String>, LlmError> {
        let resp = agent()
            .get(format!("{}/api/tags", self.base_url))
            .call()
            .map_err(map_transport)?;
        let mut body = check(resp)?;
        let text = body
            .read_to_string()
            .map_err(|e| LlmError::BadResponse(e.to_string()))?;
        parse_tags(&text)
    }

    fn payload(&self, req: &ChatRequest) -> serde_json::Value {
        json!({
            "model": self.model,
            "stream": true,
            "options": { "num_ctx": NUM_CTX, "temperature": req.temperature },
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.user },
            ],
        })
    }
}

impl Provider for Ollama {
    fn complete(
        &self,
        req: &ChatRequest,
        on_chunk: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<String, LlmError> {
        let bytes = serde_json::to_vec(&self.payload(req))
            .map_err(|e| LlmError::BadResponse(e.to_string()))?;
        let resp = agent()
            .post(format!("{}/api/chat", self.base_url))
            .header("Content-Type", "application/json")
            .send(&bytes[..])
            .map_err(map_transport)?;
        let mut body = check(resp)?;
        let mut answer = String::new();
        // Reasoning models can write their reasoning in the text, between <think> tags.
        let mut think = ThinkFilter::default();
        let mut add = |t: String| {
            if !t.is_empty() {
                on_chunk(&t);
                answer.push_str(&t);
            }
        };
        for_each_line(&mut body, cancel, |line| {
            if line.trim().is_empty() {
                return Ok(true);
            }
            let ev = parse_ollama_line(line)?;
            add(think.push(&ev.content));
            Ok(!ev.done)
        })?;
        add(think.finish());
        if answer.trim().is_empty() {
            return Err(LlmError::EmptyAnswer);
        }
        Ok(answer)
    }

    fn name(&self) -> &'static str {
        "ollama"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chunk_and_done() {
        let ev = parse_ollama_line(
            r#"{"model":"m","message":{"role":"assistant","content":"Hel"},"done":false}"#,
        )
        .unwrap();
        assert_eq!(
            ev,
            OllamaEvent {
                content: "Hel".into(),
                done: false
            }
        );
        let ev =
            parse_ollama_line(r#"{"message":{"content":""},"done":true,"eval_count":3}"#).unwrap();
        assert!(ev.done && ev.content.is_empty());
    }

    #[test]
    fn error_line_and_garbage() {
        assert_eq!(
            parse_ollama_line(r#"{"error":"model not found"}"#),
            Err(LlmError::BadResponse("model not found".into()))
        );
        assert!(matches!(
            parse_ollama_line("nope"),
            Err(LlmError::BadResponse(_))
        ));
    }

    #[test]
    fn tags() {
        let names = parse_tags(r#"{"models":[{"name":"llama3:8b"},{"name":"qwen3:4b"}]}"#).unwrap();
        assert_eq!(names, ["llama3:8b", "qwen3:4b"]);
        assert!(parse_tags(r#"{}"#).unwrap().is_empty());
    }

    #[test]
    fn payload_shape() {
        let o = Ollama::new("http://x:1/", "m");
        let p = o.payload(&ChatRequest {
            system: "s".into(),
            user: "u".into(),
            temperature: 0.2,
        });
        assert_eq!(p["stream"], true);
        assert_eq!(p["options"]["num_ctx"], 8192);
        assert_eq!(p["messages"][0]["role"], "system");
        assert_eq!(o.base_url, "http://x:1");
    }
}
