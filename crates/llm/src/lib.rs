//! cv-llm: prompts, prompt composition and AI providers.
//!
//! Version 0.1 ships [`Ollama`] and [`OpenAiCompatible`]. Apple Intelligence, the built-in
//! Qwen model, Claude Code and Codex will implement the same [`Provider`] trait and reuse
//! the same prompts and composition functions.
#![forbid(unsafe_code)]

mod anthropic;
mod compose;
mod error;
mod http;
mod models;
mod ollama;
mod openai;
mod prompts;
mod provider;
mod think;

pub use anthropic::{ANTHROPIC_BASE, Anthropic, AnthropicEvent, parse_anthropic_line};
pub use compose::{
    ALL_MEETINGS_CHARS, CHAT_HISTORY_MESSAGES, CHAT_TRANSCRIPT_CHARS, ChatMeeting,
    DEFAULT_BUDGET_CHARS, MergeSource, SummaryJob, accept_cleanup, all_meetings_chat_request,
    ask_request, dictation_cleanup_request, language_rule, meeting_chat_request, merge_request,
    pick_meetings, summarize_long, summary_request,
};
pub use error::{LlmError, provider_message};
pub use models::{MISTRAL_BASE, OPENAI_BASE, list_models, mistral_chat_models, openai_chat_models};
pub use ollama::{Ollama, OllamaEvent, parse_ollama_line};
pub use openai::{OpenAiCompatible, SseEvent, parse_sse_line};
pub use prompts::{DefaultPrompts, PromptLang, PromptTemplate, Seed, SeedKind, seeds};
pub use provider::{ChatRequest, Provider, provider_from_settings, test_provider};
pub use think::ThinkFilter;
