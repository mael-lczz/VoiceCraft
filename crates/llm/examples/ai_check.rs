//! Development check of the hosted providers' endpoints:
//! `cargo run -p cv-llm --example ai_check` (uses a deliberately invalid key unless
//! VOICECRAFT_TEST_KEY_<PROVIDER> is set).
#![allow(clippy::print_stdout)]
use cv_domain::settings::{AiSettings, ProviderKind};

fn main() {
    let ai = AiSettings::default();
    for (kind, var) in [
        (ProviderKind::Anthropic, "VOICECRAFT_TEST_KEY_ANTHROPIC"),
        (ProviderKind::OpenAi, "VOICECRAFT_TEST_KEY_OPENAI"),
        (ProviderKind::Mistral, "VOICECRAFT_TEST_KEY_MISTRAL"),
    ] {
        let key = std::env::var(var).unwrap_or_else(|_| "invalid-test-key".to_owned());
        match cv_llm::list_models(kind, &ai, Some(key)) {
            Ok(list) => println!("{kind:?}: {} models, first: {:?}", list.len(), list.first()),
            Err(e) => println!("{kind:?}: {e:?} / detail: {:?}", e.detail()),
        }
    }
}
