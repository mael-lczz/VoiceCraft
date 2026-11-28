use std::sync::atomic::AtomicBool;

use cv_domain::settings::{AiSettings, ProviderKind};

use crate::anthropic::Anthropic;
use crate::error::LlmError;
use crate::models::{MISTRAL_BASE, OPENAI_BASE};
use crate::ollama::Ollama;
use crate::openai::OpenAiCompatible;

/// A chat request: one system message and one user message.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChatRequest {
    /// System prompt.
    pub system: String,
    /// User content.
    pub user: String,
    /// Sampling temperature.
    pub temperature: f32,
}

/// Temperature used for summaries and answers.
pub(crate) const DEFAULT_TEMPERATURE: f32 = 0.2;

/// An AI backend. Future providers (Apple Intelligence, built-in Qwen, Claude Code, Codex)
/// implement this same trait.
pub trait Provider: Send + Sync {
    /// Runs a request, calling `on_chunk` with each text fragment, and returns the full
    /// answer. Returns [`LlmError::Cancelled`] when `cancel` becomes true.
    fn complete(
        &self,
        req: &ChatRequest,
        on_chunk: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> Result<String, LlmError>;

    /// Stable provider name.
    fn name(&self) -> &'static str;
}

/// Builds the provider selected in the settings. `api_key` comes from the Keychain.
pub fn provider_from_settings(ai: &AiSettings, api_key: Option<String>) -> Box<dyn Provider> {
    match ai.provider {
        ProviderKind::Ollama => Box::new(Ollama::new(&ai.ollama.base_url, &ai.ollama.model)),
        ProviderKind::OpenAiCompatible => Box::new(OpenAiCompatible::new(
            &ai.openai.base_url,
            &ai.openai.model,
            api_key,
        )),
        ProviderKind::Anthropic => Box::new(Anthropic::new(&ai.anthropic.model, api_key)),
        // Newer OpenAI models only accept their default temperature.
        ProviderKind::OpenAi => Box::new(
            OpenAiCompatible::new(OPENAI_BASE, &ai.openai_cloud.model, api_key)
                .without_temperature(),
        ),
        ProviderKind::Mistral => Box::new(OpenAiCompatible::new(
            MISTRAL_BASE,
            &ai.mistral.model,
            api_key,
        )),
    }
}

/// Sends a tiny synthetic transcript and checks that the provider answers with text.
pub fn test_provider(provider: &dyn Provider, cancel: &AtomicBool) -> Result<(), LlmError> {
    let req = ChatRequest {
        system: "Summarise the transcript in one short sentence.".to_owned(),
        user: "Alice: Let's ship the beta on Friday.\nBob: Agreed, I will prepare the notes."
            .to_owned(),
        temperature: 0.0,
    };
    let answer = provider.complete(&req, &mut |_| {}, cancel)?;
    if answer.trim().is_empty() {
        return Err(LlmError::EmptyAnswer);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(&'static str);
    impl Provider for Fake {
        fn complete(
            &self,
            _: &ChatRequest,
            on_chunk: &mut dyn FnMut(&str),
            _: &AtomicBool,
        ) -> Result<String, LlmError> {
            on_chunk(self.0);
            Ok(self.0.to_owned())
        }
        fn name(&self) -> &'static str {
            "fake"
        }
    }

    #[test]
    fn test_provider_checks_answer() {
        let c = AtomicBool::new(false);
        assert!(test_provider(&Fake("ok"), &c).is_ok());
        assert_eq!(test_provider(&Fake("  "), &c), Err(LlmError::EmptyAnswer));
    }

    #[test]
    fn factory_picks_kind() {
        let mut ai = AiSettings::default();
        assert_eq!(provider_from_settings(&ai, None).name(), "ollama");
        ai.provider = ProviderKind::OpenAiCompatible;
        assert_eq!(
            provider_from_settings(&ai, Some("k".into())).name(),
            "openai-compatible"
        );
    }
}
