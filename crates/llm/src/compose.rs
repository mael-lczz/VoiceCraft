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

/// Builds the request that tidies one dictation before it is pasted.
pub fn dictation_cleanup_request(
    text: &str,
    style: cv_domain::settings::WritingStyle,
    category: cv_domain::settings::AppCategory,
) -> ChatRequest {
    use cv_domain::settings::{AppCategory, WritingStyle};
    let tone = match style {
        WritingStyle::Natural => "Keep the speaker's own tone and wording.",
        WritingStyle::Formal => "Use a polite, professional tone, without changing the meaning.",
        WritingStyle::Casual => "Keep it casual and friendly, like a message to a colleague.",
    };
    let target = match category {
        AppCategory::Email => {
            "The text goes into an email. If it is a whole email, lay it out as one (greeting, \
             short paragraphs, sign-off only if dictated)."
        }
        AppCategory::Chat => "The text goes into a chat message: keep it short, no greeting added.",
        AppCategory::Notes => "The text goes into a note or a document.",
        AppCategory::Code => {
            "The text goes into a code editor or a terminal, often as an instruction to an AI \
             assistant: keep technical words, names and symbols exactly."
        }
        AppCategory::Other => "",
    };
    ChatRequest {
        system: format!(
            "You tidy up text that was dictated by voice and transcribed automatically. Remove \
             filler words (euh, hum, um, uh, you know, du coup when it is a filler), false \
             starts and repetitions; fix punctuation, capitals and obvious recognition errors; \
             apply corrections the speaker made aloud (\"no, I mean…\"). Never add information, \
             never answer or comment on the text, never translate: keep its language. {tone} \
             {target} Return only the final text, without quotes or explanations."
        ),
        user: text.to_owned(),
        temperature: DEFAULT_TEMPERATURE,
    }
}

/// Checks an AI clean-up before using it: returns the cleaned text, or `None` to keep the
/// original (empty answer, an explanation instead of the text, or a length change so large
/// that the meaning probably changed).
pub fn accept_cleanup(original: &str, cleaned: &str) -> Option<String> {
    let mut text = cleaned.trim();
    for (open, close) in [("\"", "\""), ("«", "»"), ("“", "”"), ("```", "```")] {
        if text.len() > open.len() + close.len() && text.starts_with(open) && text.ends_with(close)
        {
            text = text[open.len()..text.len() - close.len()].trim();
        }
    }
    if text.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let preambles = [
        "here is",
        "here's",
        "voici",
        "sure",
        "certainly",
        "bien sûr",
        "i'm sorry",
        "désolé",
    ];
    if preambles.iter().any(|p| lower.starts_with(p)) {
        return None;
    }
    let (a, b) = (original.chars().count() as f32, text.chars().count() as f32);
    let ratio = b / a.max(1.0);
    if a >= 20.0 && !(0.4..=1.6).contains(&ratio) {
        return None;
    }
    Some(text.to_owned())
}

/// Largest transcript (in characters) sent with a chat question; longer ones keep their
/// beginning and end.
pub const CHAT_TRANSCRIPT_CHARS: usize = 120_000;
/// Number of previous chat messages sent with a new question.
pub const CHAT_HISTORY_MESSAGES: usize = 10;

/// The meeting a chat question is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMeeting {
    /// Meeting title.
    pub title: String,
    /// Start date as display text.
    pub started_at_text: String,
    /// Summary, if one was written.
    pub summary: Option<String>,
    /// The user's own notes.
    pub notes: String,
    /// Transcript, one "Speaker: text" line per segment.
    pub transcript: String,
}

/// Total material (in characters) sent with a question about all meetings.
pub const ALL_MEETINGS_CHARS: usize = 150_000;
/// Material per meeting in a question about all meetings.
const PER_MEETING_CHARS: usize = 12_000;

/// Lower-case words of at least 4 letters (the ones worth matching).
fn keywords(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .map(str::to_lowercase)
        .collect()
}

/// Picks and formats the meetings sent with a question about all meetings: the ones sharing
/// the most words with the question first, then the most recent (`meetings` is newest first);
/// each contributes its summary (or the start and end of its transcript) and notes, within
/// [`ALL_MEETINGS_CHARS`].
pub fn pick_meetings(question: &str, meetings: &[ChatMeeting]) -> Vec<String> {
    let wanted = keywords(question);
    let mut scored: Vec<(usize, usize, &ChatMeeting)> = meetings
        .iter()
        .enumerate()
        .map(|(rank, m)| {
            let haystack = format!(
                "{} {} {} {}",
                m.title,
                m.summary.as_deref().unwrap_or(""),
                m.notes,
                m.transcript
            )
            .to_lowercase();
            let score = wanted
                .iter()
                .filter(|w| haystack.contains(w.as_str()))
                .count();
            (score, rank, m)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out = Vec::new();
    let mut used = 0;
    for (_, _, m) in scored {
        let body = match m.summary.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(summary) => format!("<summary>\n{}\n</summary>", summary.trim()),
            None => format!(
                "<transcript>\n{}\n</transcript>",
                shorten_middle(m.transcript.trim(), PER_MEETING_CHARS)
            ),
        };
        let notes = if m.notes.trim().is_empty() {
            String::new()
        } else {
            format!("\n<my_notes>\n{}\n</my_notes>", m.notes.trim())
        };
        let block = format!(
            "<meeting title=\"{}\" date=\"{}\">\n{body}{notes}\n</meeting>",
            m.title, m.started_at_text
        );
        if used + block.len() > ALL_MEETINGS_CHARS {
            if out.is_empty() {
                out.push(shorten_middle(&block, ALL_MEETINGS_CHARS));
            }
            break;
        }
        used += block.len();
        out.push(block);
    }
    out
}

/// Builds a question about several meetings, with the previous conversation.
pub fn all_meetings_chat_request(
    body: &str,
    blocks: &[String],
    history: &[(bool, String)],
    question: &str,
) -> ChatRequest {
    let mut user = format!("<material>\n{}\n</material>", blocks.join("\n\n"));
    let skip = history.len().saturating_sub(CHAT_HISTORY_MESSAGES);
    let previous: Vec<String> = history
        .iter()
        .skip(skip)
        .map(|(from_user, text)| {
            let who = if *from_user { "user" } else { "assistant" };
            format!("<{who}>\n{}\n</{who}>", text.trim())
        })
        .collect();
    if !previous.is_empty() {
        user.push_str(&format!(
            "\n\n<previous_conversation>\n{}\n</previous_conversation>",
            previous.join("\n")
        ));
    }
    user.push_str(&format!("\n\n<question>\n{}\n</question>", question.trim()));
    ChatRequest {
        system: format!(
            "{}\n\nThe material holds the meetings most related to the question, not always \
             all of them. Transcripts come from automatic speech recognition and may contain \
             errors. Answer in the language of the question.",
            body.trim_end()
        ),
        user,
        temperature: DEFAULT_TEMPERATURE,
    }
}

/// Keeps the beginning and the end of `text` when it is longer than `max` characters.
fn shorten_middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_owned();
    }
    let half = max / 2;
    let head: String = text.chars().take(half).collect();
    let tail: String = text.chars().skip(count - half).collect();
    format!("{head}\n[…]\n{tail}")
}

/// Builds a question about one meeting. `history` holds the previous messages
/// (`true` = the user), oldest first; only the last [`CHAT_HISTORY_MESSAGES`] are sent.
pub fn meeting_chat_request(
    body: &str,
    meeting: &ChatMeeting,
    history: &[(bool, String)],
    question: &str,
) -> ChatRequest {
    let mut material = format!(
        "<meeting title=\"{}\" date=\"{}\">\n",
        meeting.title, meeting.started_at_text
    );
    if let Some(summary) = meeting.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        material.push_str(&format!("<summary>\n{}\n</summary>\n", summary.trim()));
    }
    if !meeting.notes.trim().is_empty() {
        material.push_str(&format!(
            "<my_notes>\n{}\n</my_notes>\n",
            meeting.notes.trim()
        ));
    }
    material.push_str(&format!(
        "<transcript>\n{}\n</transcript>\n</meeting>",
        shorten_middle(meeting.transcript.trim(), CHAT_TRANSCRIPT_CHARS)
    ));
    let mut user = format!("<material>\n{material}\n</material>");
    let skip = history.len().saturating_sub(CHAT_HISTORY_MESSAGES);
    let previous: Vec<String> = history
        .iter()
        .skip(skip)
        .map(|(from_user, text)| {
            let who = if *from_user { "user" } else { "assistant" };
            format!("<{who}>\n{}\n</{who}>", text.trim())
        })
        .collect();
    if !previous.is_empty() {
        user.push_str(&format!(
            "\n\n<previous_conversation>\n{}\n</previous_conversation>",
            previous.join("\n")
        ));
    }
    user.push_str(&format!("\n\n<question>\n{}\n</question>", question.trim()));
    ChatRequest {
        system: format!(
            "{}\n\nAll the material comes from a single meeting, so there is no need to cite \
             its title and date after every fact. The transcript comes from automatic speech \
             recognition and may contain recognition errors: say so when a passage is unclear \
             instead of guessing. Answer in the language of the question.",
            body.trim_end()
        ),
        user,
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

    #[test]
    fn chat_request_contains_material_history_and_question() {
        let m = ChatMeeting {
            title: "Point budget".into(),
            started_at_text: "28/11/2026".into(),
            summary: Some("## Points clés".into()),
            notes: String::new(),
            transcript: "Moi: on valide le budget".into(),
        };
        let history: Vec<(bool, String)> = (0..14)
            .map(|i| (i % 2 == 0, format!("message {i}")))
            .collect();
        let req = meeting_chat_request("Answer.", &m, &history, "Qui valide ?");
        assert!(req.user.contains("<summary>\n## Points clés"));
        assert!(!req.user.contains("<my_notes>"));
        assert!(req.user.contains("on valide le budget"));
        assert!(
            !req.user.contains("message 3\n"),
            "old messages are dropped"
        );
        assert!(req.user.contains("message 13"));
        assert!(req.user.ends_with("<question>\nQui valide ?\n</question>"));
        assert!(req.system.starts_with("Answer."));
        assert!(req.system.contains("language of the question"));
    }

    #[test]
    fn long_transcripts_keep_both_ends() {
        let text = format!("{}{}", "a".repeat(10), "b".repeat(10));
        let short = shorten_middle(&text, 8);
        assert!(short.starts_with("aaaa\n[…]\n") && short.ends_with("bbbb"));
        assert_eq!(shorten_middle("abc", 8), "abc");
    }

    #[test]
    fn cleanup_guard_keeps_the_original_when_in_doubt() {
        let original = "euh alors je pense que on devrait euh partir demain matin";
        assert_eq!(
            accept_cleanup(original, "\"Je pense qu'on devrait partir demain matin.\""),
            Some("Je pense qu'on devrait partir demain matin.".to_owned())
        );
        assert_eq!(accept_cleanup(original, "  "), None);
        assert_eq!(
            accept_cleanup(original, "Voici le texte corrigé : Je pense…"),
            None
        );
        assert_eq!(
            accept_cleanup(original, "Ok."),
            None,
            "too short: meaning lost"
        );
        assert_eq!(accept_cleanup("oui", "Oui."), Some("Oui.".to_owned()));
    }

    #[test]
    fn cleanup_request_mentions_style_and_app() {
        use cv_domain::settings::{AppCategory, WritingStyle};
        let r = dictation_cleanup_request("salut", WritingStyle::Formal, AppCategory::Email);
        assert!(r.system.contains("professional") && r.system.contains("email"));
        assert_eq!(r.user, "salut");
    }

    #[test]
    fn related_meetings_come_first_within_budget() {
        let meeting = |title: &str, transcript: &str| ChatMeeting {
            title: title.into(),
            started_at_text: "01/12/2026".into(),
            summary: None,
            notes: String::new(),
            transcript: transcript.into(),
        };
        let meetings = [
            meeting("Point hebdo", "on parle du planning"),
            meeting("Budget", "le budget marketing est validé"),
        ];
        let blocks = pick_meetings("Quel budget marketing ?", &meetings);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[0].contains("title=\"Budget\""));
        let req = all_meetings_chat_request("Answer.", &blocks, &[], "Quel budget ?");
        assert!(req.user.contains("<question>\nQuel budget ?"));
    }
}
