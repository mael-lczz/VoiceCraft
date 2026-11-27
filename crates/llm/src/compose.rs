//! Prompt composition. Pure functions plus the long-transcript condensation flow.

use std::sync::atomic::{AtomicBool, Ordering};

use cv_domain::settings::SummaryLanguage;

use crate::error::LlmError;
use crate::prompts::{DefaultPrompts, PromptLang};
use crate::provider::{ChatRequest, DEFAULT_TEMPERATURE, Provider};

/// Default size (in characters) of a transcript part sent in one call.
pub const DEFAULT_BUDGET_CHARS: usize = 24_000;

/// One meeting given to [`merge_request`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeSource {
    /// Meeting title.
    pub title: String,
    /// Start date as display text.
    pub started_at_text: String,
    /// Summary, preferred when present.
    pub summary: Option<String>,
    /// Transcript, used when there is no summary.
    pub transcript: String,
}

fn language_name(code: &str) -> String {
    let base = code.trim().split(['-', '_']).next().unwrap_or("");
    match base.to_ascii_lowercase().as_str() {
        "en" => "English",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "it" => "Italian",
        "pt" => "Portuguese",
        "nl" => "Dutch",
        _ => return code.trim().to_owned(),
    }
    .to_owned()
}

/// The instruction appended to every system prompt to set the output language.
pub fn language_rule(lang: &SummaryLanguage) -> String {
    match lang {
        SummaryLanguage::SameAsMeeting => "Write your answer in the main language spoken in \
             the transcript, even if these instructions are in another language."
            .to_owned(),
        SummaryLanguage::Code(code) => format!(
            "Write your entire answer in {}, even if these instructions or the material are in \
             another language.",
            language_name(code)
        ),
    }
}

fn system_with_rule(body: &str, lang: &SummaryLanguage) -> String {
    format!("{}\n\n{}", body.trim_end(), language_rule(lang))
}

/// Builds a summary request. The language rule is always appended to `body`.
pub fn summary_request(
    body: &str,
    transcript: &str,
    my_notes: &str,
    lang: &SummaryLanguage,
) -> ChatRequest {
    let mut user = format!("<transcript>\n{transcript}\n</transcript>");
    if !my_notes.trim().is_empty() {
        user.push_str(&format!("\n\n<my_notes>\n{}\n</my_notes>", my_notes.trim()));
    }
    ChatRequest {
        system: system_with_rule(body, lang),
        user,
        temperature: DEFAULT_TEMPERATURE,
    }
}

/// Builds a merge request. Each meeting contributes its summary, or its transcript if it
/// has no summary.
pub fn merge_request(body: &str, meetings: &[MergeSource], lang: &SummaryLanguage) -> ChatRequest {
    let blocks: Vec<String> = meetings
        .iter()
        .map(|m| {
            let (kind, text) = match m.summary.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(s) => ("summary", s),
                None => ("transcript", m.transcript.as_str()),
            };
            format!(
                "<meeting title=\"{}\" date=\"{}\" content=\"{kind}\">\n{}\n</meeting>",
                m.title, m.started_at_text, text
            )
        })
        .collect();
    ChatRequest {
        system: system_with_rule(body, lang),
        user: blocks.join("\n\n"),
        temperature: DEFAULT_TEMPERATURE,
    }
}

/// Builds a question request. `context_blocks` are pre-labelled meeting excerpts.
pub fn ask_request(
    body: &str,
    question: &str,
    context_blocks: &[String],
    lang: &SummaryLanguage,
) -> ChatRequest {
    let context = context_blocks.join("\n\n");
    ChatRequest {
        system: system_with_rule(body, lang),
        user: format!("<material>\n{context}\n</material>\n\n<question>\n{question}\n</question>"),
        temperature: DEFAULT_TEMPERATURE,
    }
}

/// Groups segments into parts of at most `budget` characters. A single segment larger than
/// the budget forms its own part.
fn group_segments(segments: &[String], budget: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for seg in segments {
        let extra = if current.is_empty() { 0 } else { 1 };
        if !current.is_empty() && current.chars().count() + extra + seg.chars().count() > budget {
            parts.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(seg);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// Inputs of [`summarize_long`].
#[derive(Debug, Clone, Copy)]
pub struct SummaryJob<'a> {
    /// Summary prompt body (default or custom).
    pub body: &'a str,
    /// Transcript split in segments.
    pub transcript_segments: &'a [String],
    /// The user's own notes (may be empty).
    pub notes: &'a str,
    /// Output language.
    pub lang: &'a SummaryLanguage,
    /// Maximum characters per call (see [`DEFAULT_BUDGET_CHARS`]).
    pub budget_chars: usize,
}

/// Summarises a transcript, condensing it in parts first when it exceeds `budget_chars`
/// `budget_chars`. `on_chunk` receives only the final summary text.
pub fn summarize_long(
    provider: &dyn Provider,
    job: &SummaryJob<'_>,
    on_chunk: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> Result<String, LlmError> {
    let SummaryJob {
        body,
        transcript_segments,
        notes,
        lang,
        budget_chars,
    } = *job;
    let joined = transcript_segments.join("\n");
    if joined.chars().count() <= budget_chars {
        let req = summary_request(body, &joined, notes, lang);
        return provider.complete(&req, on_chunk, cancel);
    }
    let condense_body = DefaultPrompts::condense(PromptLang::En);
    let mut condensed = Vec::new();
    for part in group_segments(transcript_segments, budget_chars) {
        if cancel.load(Ordering::Relaxed) {
            return Err(LlmError::Cancelled);
        }
        let req = ChatRequest {
            system: system_with_rule(condense_body, lang),
            user: part,
            temperature: DEFAULT_TEMPERATURE,
        };
        condensed.push(provider.complete(&req, &mut |_| {}, cancel)?);
    }
    let req = summary_request(body, &condensed.join("\n\n"), notes, lang);
    provider.complete(&req, on_chunk, cancel)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Recorder {
        calls: Mutex<Vec<ChatRequest>>,
    }

    impl Provider for Recorder {
        fn complete(
            &self,
            req: &ChatRequest,
            on_chunk: &mut dyn FnMut(&str),
            _: &AtomicBool,
        ) -> Result<String, LlmError> {
            let mut calls = self.calls.lock().map_err(|_| LlmError::Cancelled)?;
            calls.push(req.clone());
            let out = format!("out{}", calls.len());
            on_chunk(&out);
            Ok(out)
        }
        fn name(&self) -> &'static str {
            "recorder"
        }
    }

    fn calls(r: &Recorder) -> Vec<ChatRequest> {
        r.calls.lock().unwrap().clone()
    }

    #[test]
    fn rule_variants() {
        assert!(language_rule(&SummaryLanguage::SameAsMeeting).contains("main language"));
        let fr = language_rule(&SummaryLanguage::Code("fr".into()));
        assert!(fr.contains("French") && fr.contains("entire answer"));
        for (c, n) in [
            ("en", "English"),
            ("de", "German"),
            ("es", "Spanish"),
            ("it", "Italian"),
            ("pt-BR", "Portuguese"),
            ("nl", "Dutch"),
        ] {
            assert!(language_rule(&SummaryLanguage::Code(c.into())).contains(n));
        }
        assert!(language_rule(&SummaryLanguage::Code("sv".into())).contains(" sv,"));
    }

    #[test]
    fn summary_request_always_has_rule() {
        let lang = SummaryLanguage::Code("de".into());
        let r = summary_request("Custom body.\n", "hello", "", &lang);
        assert!(r.system.starts_with("Custom body.\n\n"));
        assert!(r.system.ends_with(&language_rule(&lang)));
        assert!(r.user.contains("hello") && !r.user.contains("my_notes"));
        let r = summary_request("b", "hello", "  mine ", &lang);
        assert!(r.user.contains("<my_notes>\nmine\n</my_notes>"));
    }

    #[test]
    fn merge_prefers_summary() {
        let src = [
            MergeSource {
                title: "A".into(),
                started_at_text: "2025-01-01".into(),
                summary: Some("sum".into()),
                transcript: "tr-a".into(),
            },
            MergeSource {
                title: "B".into(),
                started_at_text: "2025-01-02".into(),
                summary: None,
                transcript: "tr-b".into(),
            },
        ];
        let r = merge_request("body", &src, &SummaryLanguage::SameAsMeeting);
        assert!(r.user.contains("sum") && !r.user.contains("tr-a"));
        assert!(r.user.contains("tr-b") && r.user.contains("title=\"B\""));
        assert!(r.system.contains("main language"));
    }

    #[test]
    fn ask_has_question_and_rule() {
        let r = ask_request(
            "body",
            "Who?",
            &["one".into(), "two".into()],
            &SummaryLanguage::Code("fr".into()),
        );
        assert!(r.user.contains("one\n\ntwo") && r.user.contains("Who?"));
        assert!(r.system.contains("French"));
    }

    #[test]
    fn grouping() {
        let segs: Vec<String> = ["aaaa", "bbbb", "cccc", "dddddddddd"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let parts = group_segments(&segs, 9);
        assert_eq!(parts, ["aaaa\nbbbb", "cccc", "dddddddddd"]);
        assert!(group_segments(&[], 9).is_empty());
    }

    #[test]
    fn short_path_one_call() {
        let r = Recorder::default();
        let segs = vec!["hello".to_owned(), "world".to_owned()];
        let lang = SummaryLanguage::Code("fr".into());
        let out = summarize_long(
            &r,
            &SummaryJob {
                body: "BODY",
                transcript_segments: &segs,
                notes: "",
                lang: &lang,
                budget_chars: 100,
            },
            &mut |_| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(out, "out1");
        let c = calls(&r);
        assert_eq!(c.len(), 1);
        assert!(c[0].system.starts_with("BODY") && c[0].system.contains("French"));
        assert!(c[0].user.contains("hello\nworld"));
    }

    #[test]
    fn long_path_n_plus_one_calls() {
        let r = Recorder::default();
        let segs: Vec<String> = (0..6).map(|_| "x".repeat(10)).collect();
        let lang = SummaryLanguage::SameAsMeeting;
        let mut streamed = Vec::new();
        let out = summarize_long(
            &r,
            &SummaryJob {
                body: "BODY",
                transcript_segments: &segs,
                notes: "my notes",
                lang: &lang,
                budget_chars: 25,
            },
            &mut |c| streamed.push(c.to_owned()),
            &AtomicBool::new(false),
        )
        .unwrap();
        let c = calls(&r);
        // 6 segments of 10 chars, 2 per part (21 chars) -> 3 parts + final.
        assert_eq!(c.len(), 4);
        assert_eq!(out, "out4");
        assert_eq!(streamed, ["out4"]);
        let rule = language_rule(&lang);
        assert!(c.iter().all(|q| q.system.ends_with(&rule)));
        assert!(!c[0].system.starts_with("BODY"));
        assert!(c[3].system.starts_with("BODY"));
        assert!(c[3].user.contains("out1\n\nout2\n\nout3"));
        assert!(c[3].user.contains("my notes"));
    }

    #[test]
    fn cancelled_before_condensing() {
        let r = Recorder::default();
        let segs: Vec<String> = (0..4).map(|_| "x".repeat(10)).collect();
        let res = summarize_long(
            &r,
            &SummaryJob {
                body: "B",
                transcript_segments: &segs,
                notes: "",
                lang: &SummaryLanguage::SameAsMeeting,
                budget_chars: 15,
            },
            &mut |_| {},
            &AtomicBool::new(true),
        );
        assert_eq!(res, Err(LlmError::Cancelled));
        assert!(calls(&r).is_empty());
    }
}
