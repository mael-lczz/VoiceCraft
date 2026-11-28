//! Ready-made providers (Claude, ChatGPT, Mistral) and their model lists.

use cv_domain::settings::{AiSettings, ProviderKind};
use serde_json::Value;

use crate::anthropic::Anthropic;
use crate::error::LlmError;
use crate::ollama::Ollama;
use crate::openai::OpenAiCompatible;

/// OpenAI API root.
pub const OPENAI_BASE: &str = "https://api.openai.com/v1";
/// Mistral API root.
pub const MISTRAL_BASE: &str = "https://api.mistral.ai/v1";

/// Words that mark models not meant for chat (embeddings, speech, images…).
const NOT_CHAT: [&str; 14] = [
    "embed",
    "tts",
    "whisper",
    "dall-e",
    "audio",
    "realtime",
    "transcribe",
    "image",
    "moderation",
    "search",
    "ocr",
    "instruct",
    "babbage",
    "davinci",
];

fn created(m: &Value) -> i64 {
    m.get("created").and_then(Value::as_i64).unwrap_or(0)
}

/// Chat models from an OpenAI `GET /models` response, newest first.
pub fn openai_chat_models(text: &str) -> Result<Vec<String>, LlmError> {
    let v: Value = serde_json::from_str(text).map_err(|e| LlmError::BadResponse(e.to_string()))?;
    let mut list: Vec<&Value> = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| LlmError::BadResponse("no data".into()))?
        .iter()
        .filter(|m| {
            let id = m.get("id").and_then(Value::as_str).unwrap_or_default();
            let chat_family = id.starts_with("gpt-")
                || id.starts_with("chatgpt-")
                || (id.starts_with('o') && id.chars().nth(1).is_some_and(|c| c.is_ascii_digit()));
            chat_family && !NOT_CHAT.iter().any(|w| id.contains(w))
        })
        .collect();
    list.sort_by_key(|m| std::cmp::Reverse(created(m)));
    Ok(list
        .iter()
        .filter_map(|m| m.get("id").and_then(Value::as_str))
        .map(str::to_owned)
        .collect())
}

/// Chat models from a Mistral `GET /models` response: "-latest" aliases first.
pub fn mistral_chat_models(text: &str) -> Result<Vec<String>, LlmError> {
    let v: Value = serde_json::from_str(text).map_err(|e| LlmError::BadResponse(e.to_string()))?;
    let mut ids: Vec<String> = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| LlmError::BadResponse("no data".into()))?
        .iter()
        .filter(|m| {
            m.pointer("/capabilities/completion_chat")
                .and_then(Value::as_bool)
                .unwrap_or(true)
        })
        .filter_map(|m| m.get("id").and_then(Value::as_str))
        .filter(|id| !NOT_CHAT.iter().any(|w| id.contains(w)))
        .map(str::to_owned)
        .collect();
    ids.sort_by_key(|id| (!id.ends_with("-latest"), id.clone()));
    ids.dedup();
    Ok(ids)
}

/// Lists the chat models of `kind` (needs its API key, except Ollama).
pub fn list_models(
    kind: ProviderKind,
    ai: &AiSettings,
    api_key: Option<String>,
) -> Result<Vec<String>, LlmError> {
    match kind {
        ProviderKind::Anthropic => Anthropic::new("", api_key).list_models(),
        ProviderKind::OpenAi => {
            openai_chat_models(&OpenAiCompatible::new(OPENAI_BASE, "", api_key).list_models()?)
        }
        ProviderKind::Mistral => {
            mistral_chat_models(&OpenAiCompatible::new(MISTRAL_BASE, "", api_key).list_models()?)
        }
        ProviderKind::OpenAiCompatible => crate::anthropic::parse_model_ids(
            &OpenAiCompatible::new(&ai.openai.base_url, "", api_key).list_models()?,
        ),
        ProviderKind::Ollama => Ollama::new(&ai.ollama.base_url, "").list_models(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_list_keeps_chat_models_newest_first() {
        let text = r#"{"data":[
            {"id":"gpt-old","created":1},
            {"id":"text-embedding-3-small","created":9},
            {"id":"gpt-new","created":5},
            {"id":"o9-mini","created":3},
            {"id":"gpt-x-tts","created":7},
            {"id":"whisper-1","created":2}
        ]}"#;
        assert_eq!(
            openai_chat_models(text).unwrap(),
            ["gpt-new", "o9-mini", "gpt-old"]
        );
    }

    #[test]
    fn mistral_list_prefers_latest_aliases_and_chat_models() {
        let text = r#"{"data":[
            {"id":"mistral-medium-2508","capabilities":{"completion_chat":true}},
            {"id":"mistral-embed","capabilities":{"completion_chat":false}},
            {"id":"mistral-medium-latest","capabilities":{"completion_chat":true}},
            {"id":"codestral-latest"}
        ]}"#;
        assert_eq!(
            mistral_chat_models(text).unwrap(),
            [
                "codestral-latest",
                "mistral-medium-latest",
                "mistral-medium-2508"
            ]
        );
    }
}
