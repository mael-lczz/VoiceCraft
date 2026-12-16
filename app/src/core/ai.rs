//! Summaries, merges and meeting chat answers through the configured AI provider.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use cv_domain::app::{AiTask, FailureKind};
use cv_domain::{AiJob, MeetingId, PromptId, SummaryLanguage};
use cv_llm::{
    ChatMeeting, DEFAULT_BUDGET_CHARS, DefaultPrompts, LlmError, MergeSource, PromptLang,
    PromptTemplate, Provider, SummaryJob, all_meetings_chat_request, meeting_chat_request,
    merge_request, pick_meetings, provider_from_settings, summarize_long, test_provider,
};
use cv_storage::{PromptKind, SegmentSource};

use super::Services;

/// Keeps with the meeting why its summary could not be written (shown with "Try again") and
/// says so in the pill.
pub(crate) fn summary_failed(sv: &Services, meeting: MeetingId, kind: FailureKind) {
    let _ = sv.storage.set_summary_error(meeting, Some(kind.ai_key()));
    super::meeting::alert(sv, cv_domain::app::MeetingAlert::SummaryFailed);
    sv.data_changed();
}

pub(crate) fn failure(e: &LlmError) -> FailureKind {
    match e {
        LlmError::Offline => FailureKind::AiOffline,
        LlmError::Auth(_) => FailureKind::AiAuth,
        LlmError::Billing(_) => FailureKind::AiBilling,
        LlmError::NotFound(_) => FailureKind::AiModelNotFound,
        LlmError::RateLimited(_) => FailureKind::AiRateLimited,
        LlmError::Refused => FailureKind::AiRefused,
        _ => FailureKind::AiOther,
    }
}

/// Records the provider's explanation of an error for the UI, and returns its category.
pub(crate) fn report(sv: &Services, e: &LlmError) -> FailureKind {
    let detail = e.detail();
    let kind = failure(e);
    let provider = sv.settings().ai.provider;
    // Never the provider's message: it can quote the request.
    let status = match e {
        LlmError::Http { status, .. } => format!(" (HTTP {status})"),
        _ => String::new(),
    };
    cv_storage::diagnostic::log("ai", &format!("{provider:?} failed: {kind:?}{status}"));
    sv.state.update(|s| s.ai_error_detail = detail);
    kind
}

/// API key of a provider, from the Keychain.
pub(crate) fn api_key(kind: cv_domain::settings::ProviderKind) -> Option<String> {
    kind.keychain_account()
        .and_then(|account| cv_platform_macos::keychain::get(account).ok().flatten())
}

fn prompt_lang(sv: &Services) -> PromptLang {
    let s = sv.settings();
    match super::ui_lang(&s, sv.system_lang) {
        cv_i18n::Lang::Fr => PromptLang::Fr,
        cv_i18n::Lang::En => PromptLang::En,
    }
}

/// The provider of the settings, with the model chosen for `job`.
pub(crate) fn provider(sv: &Services, job: AiJob) -> Box<dyn Provider> {
    let ai = sv.settings().ai;
    let key = api_key(ai.provider);
    provider_from_settings(&ai.for_job(job), key)
}

/// The provider of the settings with its main model ("Test").
fn main_provider(sv: &Services) -> Box<dyn Provider> {
    let ai = sv.settings().ai;
    let key = api_key(ai.provider);
    provider_from_settings(&ai, key)
}

/// Body of the chosen prompt, falling back to the default of that kind.
fn prompt_body(sv: &Services, id: Option<PromptId>, kind: PromptKind) -> String {
    if let Some(p) = id.and_then(|id| sv.storage.get_prompt(id).ok()) {
        return p.body;
    }
    if let Some(p) = sv
        .storage
        .list_prompts(kind)
        .ok()
        .and_then(|l| l.into_iter().find(|p| p.is_default))
    {
        return p.body;
    }
    let which = match kind {
        PromptKind::Summary => PromptTemplate::SummaryDefault,
        PromptKind::Merge => PromptTemplate::MergeDefault,
        PromptKind::Ask => PromptTemplate::AskDefault,
    };
    DefaultPrompts::get(prompt_lang(sv), which).to_owned()
}

/// Start of the transcript lines the user marked important.
const MARKED: &str = "★";

/// Adds what the ★ lines mean when the transcript has some.
fn with_marks_rule<S: AsRef<str>>(body: String, mut lines: impl Iterator<Item = S>) -> String {
    if !lines.any(|l| l.as_ref().starts_with(MARKED)) {
        return body;
    }
    format!(
        "{}\n\nLines starting with {MARKED} were marked as important by the user during the \
         meeting. Make sure what they say is in your answer, and point it out with {MARKED}.",
        body.trim_end()
    )
}

/// A meeting's transcript as "Speaker: text" lines (★ first when marked important). The other participants carry the name
/// the user gave them, else "Person n"; "Them" when the voices were not told apart.
fn transcript_lines(sv: &Services, id: MeetingId) -> Vec<String> {
    let segments = sv.storage.list_segments(id).unwrap_or_default();
    let names = sv.storage.speaker_names(id).unwrap_or_default();
    let people = cv_ui::format::speaker_labels(&segments, &names, |n| {
        sv.t_args(
            "meeting-speaker-person",
            &[("number", cv_i18n::Arg::Num(f64::from(n)))],
        )
    });
    let marks = sv.storage.list_marks(id).unwrap_or_default();
    segments
        .into_iter()
        .map(|s| {
            let identified = s
                .speaker
                .and_then(|n| people.get(usize::try_from(n).ok()?).cloned());
            let who = match (s.source, identified) {
                (SegmentSource::Me, _) => me_label(sv),
                (_, Some(label)) => label,
                (SegmentSource::Them, None) => sv.t("meeting-speaker-them"),
                (SegmentSource::File, None) => sv.t("meeting-speaker-file"),
            };
            let star = if marks.iter().any(|m| m.covers(s.start_ms, s.end_ms)) {
                format!("{MARKED} ")
            } else {
                String::new()
            };
            format!("{star}{who}: {}", s.text.trim())
        })
        .collect()
}

fn transcript_text(sv: &Services, id: MeetingId) -> String {
    transcript_lines(sv, id).join("\n")
}

/// Label of the user's side in transcripts sent to the AI: their first name, or "Me".
fn me_label(sv: &Services) -> String {
    sv.settings()
        .user_name()
        .map_or_else(|| sv.t("meeting-speaker-me"), str::to_owned)
}

/// Adds who is who to a prompt: the user's first name when given, and the automatic speaker
/// labels never to be written.
fn with_speakers(sv: &Services, body: String) -> String {
    let body = match sv.settings().user_name() {
        Some(name) => format!(
            "{}\n\nIn the transcript, \"{name}\" is the user, who recorded the meeting; \"{}\" \
             and every other name are the other participants. Refer to the user by this first name when relevant.",
            body.trim_end(),
            sv.t("meeting-speaker-them")
        ),
        None => body,
    };
    with_label_rule(sv, body)
}

/// Most vocabulary words given to the AI.
const MAX_VOCABULARY_HINTS: usize = 200;

/// The words of Vocabulary, for the AI to spell names and terms right (setting, on by
/// default).
fn vocabulary_hint(sv: &Services) -> Option<String> {
    if !sv.settings().ai.share_vocabulary {
        return None;
    }
    let entries = sv.storage.list_vocab().ok()?;
    vocabulary_line(
        entries
            .iter()
            .map(|e| (e.phrase.as_str(), e.replacement.as_str())),
    )
}

/// One line listing the vocabulary; a `phrase → replacement` entry says how the word may appear
/// misheard. `None` when there is nothing to say.
fn vocabulary_line<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> Option<String> {
    let words: Vec<String> = entries
        .take(MAX_VOCABULARY_HINTS)
        .filter_map(|(phrase, replacement)| {
            let (phrase, replacement) = (phrase.trim(), replacement.trim());
            if replacement.is_empty() {
                return (!phrase.is_empty()).then(|| phrase.to_owned());
            }
            if phrase.is_empty() || phrase.eq_ignore_ascii_case(replacement) {
                return Some(replacement.to_owned());
            }
            Some(format!("{replacement} (may appear as \"{phrase}\")"))
        })
        .collect();
    (!words.is_empty()).then(|| {
        format!(
            "Words and names the user uses; the transcript may contain them misheard or misspelt. \
             Write them exactly this way: {}.",
            words.join("; ")
        )
    })
}

/// Adds the rule about automatic speaker labels ("Person 1", "Them"…), for prompts the user
/// wrote too, and the words of Vocabulary.
fn with_label_rule(sv: &Services, body: String) -> String {
    let person = |n: f64| {
        sv.t_args(
            "meeting-speaker-person",
            &[("number", cv_i18n::Arg::Num(n))],
        )
    };
    let mut labels = vec![
        person(1.0),
        person(2.0),
        sv.t("meeting-speaker-them"),
        sv.t("meeting-speaker-file"),
    ];
    if sv.settings().user_name().is_none() {
        labels.push(sv.t("meeting-speaker-me"));
    }
    let labels = labels
        .iter()
        .map(|l| format!("\"{l}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = format!(
        "{}\n\nSpeaker labels such as {labels} are added automatically by the recorder; they are \
         not names. Never write them in your answer. Name someone only when their name is said in \
         the material or the notes and it is clear who it belongs to; otherwise refer to people \
         without naming them (a participant, another person, the teacher, a student…) or use an \
         impersonal phrasing.",
        body.trim_end()
    );
    if let Some(words) = vocabulary_hint(sv) {
        out.push_str("\n\n");
        out.push_str(&words);
    }
    out
}

fn language_code(lang: &SummaryLanguage) -> Option<String> {
    match lang {
        SummaryLanguage::SameAsMeeting => None,
        SummaryLanguage::Code(c) => Some(c.clone()),
    }
}

/// Runs AI tasks one at a time; a new task cancels nothing, it waits its turn.
#[derive(Debug, Clone, Default)]
pub struct AiService {
    cancel: Arc<AtomicBool>,
}

impl AiService {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    fn spawn(&self, sv: &Services, job: impl FnOnce(&Services, &AtomicBool) + Send + 'static) {
        self.cancel.store(false, Ordering::SeqCst);
        let cancel = self.cancel.clone();
        sv.set_state(|s| s.ai = None);
        let sv = sv.clone();
        let _ = thread::Builder::new()
            .name("cv-ai".into())
            .spawn(move || job(&sv, &cancel));
    }

    /// Writes (or rewrites) the summary of a meeting.
    pub fn summarize(&self, sv: &Services, meeting: MeetingId, prompt: Option<PromptId>) {
        self.spawn(sv, move |sv, cancel| {
            let settings = sv.settings();
            let prompt = prompt.or(settings.meetings.summary_prompt_id);
            let body = with_speakers(sv, prompt_body(sv, prompt, PromptKind::Summary));
            let Ok(m) = sv.storage.get_meeting(meeting) else {
                return;
            };
            let segments: Vec<String> = transcript_lines(sv, meeting);
            let body = with_marks_rule(body, segments.iter());
            let lang = settings.meetings.summary_language.clone();
            let job = SummaryJob {
                body: &body,
                transcript_segments: &segments,
                notes: &m.my_notes,
                lang: &lang,
                budget_chars: DEFAULT_BUDGET_CHARS,
            };
            sv.set_state(|s| {
                s.ai = Some(AiTask::Summarizing {
                    meeting,
                    partial: String::new(),
                })
            });
            let provider = provider(sv, AiJob::Summary);
            let mut partial = String::new();
            let mut last = Instant::now();
            let result = summarize_long(
                provider.as_ref(),
                &job,
                &mut |chunk| {
                    partial.push_str(chunk);
                    if last.elapsed().as_millis() > 120 {
                        last = Instant::now();
                        let p = partial.clone();
                        sv.set_state(|s| {
                            s.ai = Some(AiTask::Summarizing {
                                meeting,
                                partial: p,
                            })
                        });
                    }
                },
                cancel,
            );
            match result {
                Ok(text) => {
                    let _ = sv.storage.set_summary(
                        meeting,
                        &text,
                        prompt,
                        language_code(&lang).as_deref(),
                    );
                    sv.set_state(|s| s.ai = Some(AiTask::Done { meeting }));
                    sv.data_changed();
                }
                Err(LlmError::Cancelled) => sv.set_state(|s| s.ai = None),
                Err(e) => {
                    let kind = report(sv, &e);
                    summary_failed(sv, meeting, kind);
                    sv.set_state(|s| s.ai = Some(AiTask::Failed { kind }));
                }
            }
        });
    }

    /// Creates a merged meeting from `meetings` (originals kept) and writes its notes.
    pub fn merge(
        &self,
        sv: &Services,
        meetings: Vec<MeetingId>,
        prompt: Option<PromptId>,
        title: String,
    ) {
        self.spawn(sv, move |sv, cancel| {
            let Ok(merged) = sv.storage.create_merged_meeting(&title, &meetings) else {
                sv.set_state(|s| {
                    s.ai = Some(AiTask::Failed {
                        kind: FailureKind::Storage,
                    })
                });
                return;
            };
            sv.data_changed();
            let settings = sv.settings();
            let prompt = prompt.or(settings.meetings.merge_prompt_id);
            let body = with_label_rule(sv, prompt_body(sv, prompt, PromptKind::Merge));
            let mut sources: Vec<(i64, MergeSource)> = meetings
                .iter()
                .filter_map(|id| sv.storage.get_meeting(*id).ok())
                .map(|m| {
                    let transcript = sv
                        .storage
                        .list_segments(m.id)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|s| s.text)
                        .collect::<Vec<_>>()
                        .join("\n");
                    (
                        m.started_at_ms,
                        MergeSource {
                            title: m.title.clone(),
                            started_at_text: super::format_date(m.started_at_ms),
                            summary: m.summary.clone(),
                            transcript,
                        },
                    )
                })
                .collect();
            sources.sort_by_key(|(t, _)| *t);
            let sources: Vec<MergeSource> = sources.into_iter().map(|(_, s)| s).collect();
            let lang = settings.meetings.summary_language.clone();
            let req = merge_request(&body, &sources, &lang);
            sv.set_state(|s| {
                s.ai = Some(AiTask::Merging {
                    partial: String::new(),
                })
            });
            let provider = provider(sv, AiJob::Summary);
            let mut partial = String::new();
            let mut last = Instant::now();
            let result = provider.complete(
                &req,
                &mut |chunk| {
                    partial.push_str(chunk);
                    if last.elapsed().as_millis() > 120 {
                        last = Instant::now();
                        let p = partial.clone();
                        sv.set_state(|s| s.ai = Some(AiTask::Merging { partial: p }));
                    }
                },
                cancel,
            );
            match result {
                Ok(text) => {
                    let _ = sv.storage.set_summary(
                        merged,
                        &text,
                        prompt,
                        language_code(&lang).as_deref(),
                    );
                    sv.set_state(|s| s.ai = Some(AiTask::Done { meeting: merged }));
                    sv.data_changed();
                }
                Err(LlmError::Cancelled) => sv.set_state(|s| s.ai = None),
                Err(e) => {
                    let kind = report(sv, &e);
                    summary_failed(sv, merged, kind);
                    sv.set_state(|s| s.ai = Some(AiTask::Failed { kind }));
                }
            }
        });
    }

    /// Answers a question about one meeting; the question and the answer are saved in its chat.
    pub fn ask(&self, sv: &Services, meeting: MeetingId, question: String) {
        let question = question.trim().to_owned();
        if question.is_empty() {
            return;
        }
        self.spawn(sv, move |sv, cancel| {
            let Ok(m) = sv.storage.get_meeting(meeting) else {
                return;
            };
            let history: Vec<(bool, String)> = sv
                .storage
                .list_chat(meeting)
                .unwrap_or_default()
                .into_iter()
                .map(|c| (c.from_user, c.text))
                .collect();
            if sv
                .storage
                .add_chat_message(meeting, true, &question)
                .is_err()
            {
                sv.set_state(|s| {
                    s.ai = Some(AiTask::Failed {
                        kind: FailureKind::Storage,
                    })
                });
                return;
            }
            sv.data_changed();
            let transcript = transcript_text(sv, meeting);
            let source = ChatMeeting {
                title: m.title.clone(),
                started_at_text: super::format_date(m.started_at_ms),
                summary: m.summary.clone(),
                notes: m.my_notes.clone(),
                transcript,
            };
            let body = with_speakers(sv, prompt_body(sv, None, PromptKind::Ask));
            let body = with_marks_rule(body, source.transcript.lines());
            let req = meeting_chat_request(&body, &source, &history, &question);
            sv.set_state(|s| {
                s.ai = Some(AiTask::Answering {
                    meeting,
                    partial: String::new(),
                })
            });
            let provider = provider(sv, AiJob::Chat);
            let mut partial = String::new();
            let mut last = Instant::now();
            let result = provider.complete(
                &req,
                &mut |chunk| {
                    partial.push_str(chunk);
                    if last.elapsed().as_millis() > 120 {
                        last = Instant::now();
                        let p = partial.clone();
                        sv.set_state(|s| {
                            s.ai = Some(AiTask::Answering {
                                meeting,
                                partial: p,
                            })
                        });
                    }
                },
                cancel,
            );
            match result {
                Ok(text) => {
                    let _ = sv.storage.add_chat_message(meeting, false, text.trim());
                    sv.set_state(|s| s.ai = Some(AiTask::Done { meeting }));
                    sv.data_changed();
                }
                Err(LlmError::Cancelled) => sv.set_state(|s| s.ai = None),
                Err(e) => {
                    let kind = report(sv, &e);
                    sv.set_state(|s| s.ai = Some(AiTask::Failed { kind }));
                }
            }
        });
    }

    /// Answers a question about all meetings; saved in the global chat.
    pub fn ask_all(&self, sv: &Services, question: String) {
        let question = question.trim().to_owned();
        if question.is_empty() {
            return;
        }
        self.spawn(sv, move |sv, cancel| {
            let history: Vec<(bool, String)> = sv
                .storage
                .list_global_chat()
                .unwrap_or_default()
                .into_iter()
                .map(|c| (c.from_user, c.text))
                .collect();
            if sv.storage.add_global_chat_message(true, &question).is_err() {
                sv.set_state(|s| {
                    s.ai = Some(AiTask::Failed {
                        kind: FailureKind::Storage,
                    })
                });
                return;
            }
            sv.data_changed();
            sv.set_state(|s| {
                s.ai = Some(AiTask::AnsweringAll {
                    partial: String::new(),
                })
            });
            let meetings: Vec<ChatMeeting> = sv
                .storage
                .list_meetings(None, 2_000, 0)
                .unwrap_or_default()
                .into_iter()
                .map(|m| ChatMeeting {
                    transcript: transcript_text(sv, m.id),
                    title: m.title,
                    started_at_text: super::format_date(m.started_at_ms),
                    summary: m.summary,
                    notes: m.my_notes,
                })
                .collect();
            let blocks = pick_meetings(&question, &meetings);
            let body = with_speakers(sv, prompt_body(sv, None, PromptKind::Ask));
            let req = all_meetings_chat_request(&body, &blocks, &history, &question);
            let provider = provider(sv, AiJob::Chat);
            let mut partial = String::new();
            let mut last = Instant::now();
            let result = provider.complete(
                &req,
                &mut |chunk| {
                    partial.push_str(chunk);
                    if last.elapsed().as_millis() > 120 {
                        last = Instant::now();
                        let p = partial.clone();
                        sv.set_state(|s| s.ai = Some(AiTask::AnsweringAll { partial: p }));
                    }
                },
                cancel,
            );
            match result {
                Ok(text) => {
                    let _ = sv.storage.add_global_chat_message(false, text.trim());
                    sv.set_state(|s| s.ai = Some(AiTask::AllAnswered));
                    sv.data_changed();
                }
                Err(LlmError::Cancelled) => sv.set_state(|s| s.ai = None),
                Err(e) => {
                    let kind = report(sv, &e);
                    sv.set_state(|s| s.ai = Some(AiTask::Failed { kind }));
                }
            }
        });
    }

    /// Loads the model list of a provider in the background.
    pub fn list_models(&self, sv: &Services, kind: cv_domain::settings::ProviderKind) {
        use cv_domain::app::AiModels;
        let sv = sv.clone();
        sv.set_state(|s| s.ai_models = AiModels::Loading(kind));
        let _ = thread::Builder::new()
            .name("vc-ai-models".into())
            .spawn(move || {
                let result = cv_llm::list_models(kind, &sv.settings().ai, api_key(kind));
                let state = match result {
                    Ok(list) => AiModels::Loaded(kind, list),
                    Err(e) => AiModels::Failed(kind, report(&sv, &e)),
                };
                sv.set_state(|s| s.ai_models = state);
            });
    }

    /// Sends a tiny request to check the provider settings.
    pub fn test(&self, sv: &Services) {
        self.spawn(sv, move |sv, cancel| {
            sv.set_state(|s| {
                s.ai_test = Some(None);
                s.ai_error_detail = None;
            });
            let result =
                test_provider(main_provider(sv).as_ref(), cancel).map_err(|e| report(sv, &e));
            sv.set_state(|s| s.ai_test = Some(Some(result)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::vocabulary_line;

    #[test]
    fn vocabulary_is_listed_with_how_it_may_be_heard() {
        let line = vocabulary_line(
            [
                ("chat GPT", "ChatGPT"),
                ("Lavoisier", ""),
                ("", ""),
                ("mitose", "Mitose"),
            ]
            .into_iter(),
        )
        .unwrap();
        assert!(line.ends_with("ChatGPT (may appear as \"chat GPT\"); Lavoisier; Mitose."));
        assert_eq!(vocabulary_line(std::iter::empty()), None);
        assert_eq!(vocabulary_line([(" ", " ")].into_iter()), None);
    }
}
