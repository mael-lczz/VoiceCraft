//! Default prompts, embedded from the `prompts/` folder.

/// Prompt language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptLang {
    /// English.
    En,
    /// French.
    Fr,
}

/// A built-in prompt template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptTemplate {
    /// General meeting notes.
    SummaryDefault,
    /// Client meeting report.
    SummaryClientReport,
    /// Team stand-up.
    SummaryTeamStandup,
    /// Interview.
    SummaryInterview,
    /// Lecture or class notes.
    SummaryLecture,
    /// Merge of several meetings.
    MergeDefault,
    /// Question about meetings.
    AskDefault,
}

impl PromptTemplate {
    /// Every template, in seeding order.
    pub const ALL: [Self; 7] = [
        Self::SummaryDefault,
        Self::SummaryClientReport,
        Self::SummaryTeamStandup,
        Self::SummaryInterview,
        Self::SummaryLecture,
        Self::MergeDefault,
        Self::AskDefault,
    ];

    /// Stable key stored as `preset_key`.
    pub fn preset_key(self) -> &'static str {
        match self {
            Self::SummaryDefault => "summary-default",
            Self::SummaryClientReport => "summary-client-report",
            Self::SummaryTeamStandup => "summary-team-standup",
            Self::SummaryInterview => "summary-interview",
            Self::SummaryLecture => "summary-lecture",
            Self::MergeDefault => "merge-default",
            Self::AskDefault => "ask-default",
        }
    }

    /// i18n key of the display name.
    pub fn name_key(self) -> &'static str {
        match self {
            Self::SummaryDefault => "prompt-name-summary-default",
            Self::SummaryClientReport => "prompt-name-client-report",
            Self::SummaryTeamStandup => "prompt-name-team-standup",
            Self::SummaryInterview => "prompt-name-interview",
            Self::SummaryLecture => "prompt-name-lecture",
            Self::MergeDefault => "prompt-name-merge-default",
            Self::AskDefault => "prompt-name-ask-default",
        }
    }

    fn kind(self) -> SeedKind {
        match self {
            Self::MergeDefault => SeedKind::Merge,
            Self::AskDefault => SeedKind::Ask,
            _ => SeedKind::Summary,
        }
    }

    fn is_default(self) -> bool {
        matches!(
            self,
            Self::SummaryDefault | Self::MergeDefault | Self::AskDefault
        )
    }
}

/// Access to the embedded prompt texts.
#[derive(Debug, Clone, Copy)]
pub struct DefaultPrompts;

impl DefaultPrompts {
    /// Returns the text of a template.
    pub fn get(lang: PromptLang, which: PromptTemplate) -> &'static str {
        use PromptLang::{En, Fr};
        use PromptTemplate::*;
        match (lang, which) {
            (En, SummaryDefault) => include_str!("../prompts/en/summary-default.md"),
            (Fr, SummaryDefault) => include_str!("../prompts/fr/summary-default.md"),
            (En, SummaryClientReport) => include_str!("../prompts/en/summary-client-report.md"),
            (Fr, SummaryClientReport) => include_str!("../prompts/fr/summary-client-report.md"),
            (En, SummaryTeamStandup) => include_str!("../prompts/en/summary-team-standup.md"),
            (Fr, SummaryTeamStandup) => include_str!("../prompts/fr/summary-team-standup.md"),
            (En, SummaryInterview) => include_str!("../prompts/en/summary-interview.md"),
            (Fr, SummaryInterview) => include_str!("../prompts/fr/summary-interview.md"),
            (En, SummaryLecture) => include_str!("../prompts/en/summary-lecture.md"),
            (Fr, SummaryLecture) => include_str!("../prompts/fr/summary-lecture.md"),
            (En, MergeDefault) => include_str!("../prompts/en/merge-default.md"),
            (Fr, MergeDefault) => include_str!("../prompts/fr/merge-default.md"),
            (En, AskDefault) => include_str!("../prompts/en/ask-default.md"),
            (Fr, AskDefault) => include_str!("../prompts/fr/ask-default.md"),
        }
    }

    /// Built-in text of 0.6.1 and earlier, before the rules about speaker labels.
    fn previous(lang: PromptLang, which: PromptTemplate) -> &'static str {
        use PromptLang::{En, Fr};
        use PromptTemplate::*;
        match (lang, which) {
            (En, SummaryDefault) => include_str!("../prompts/previous/en/summary-default.md"),
            (Fr, SummaryDefault) => include_str!("../prompts/previous/fr/summary-default.md"),
            (En, SummaryClientReport) => {
                include_str!("../prompts/previous/en/summary-client-report.md")
            }
            (Fr, SummaryClientReport) => {
                include_str!("../prompts/previous/fr/summary-client-report.md")
            }
            (En, SummaryTeamStandup) => {
                include_str!("../prompts/previous/en/summary-team-standup.md")
            }
            (Fr, SummaryTeamStandup) => {
                include_str!("../prompts/previous/fr/summary-team-standup.md")
            }
            (En, SummaryInterview) => include_str!("../prompts/previous/en/summary-interview.md"),
            (Fr, SummaryInterview) => include_str!("../prompts/previous/fr/summary-interview.md"),
            (En, SummaryLecture) => include_str!("../prompts/previous/en/summary-lecture.md"),
            (Fr, SummaryLecture) => include_str!("../prompts/previous/fr/summary-lecture.md"),
            (En, MergeDefault) => include_str!("../prompts/previous/en/merge-default.md"),
            (Fr, MergeDefault) => include_str!("../prompts/previous/fr/merge-default.md"),
            (En, AskDefault) => include_str!("../prompts/previous/en/ask-default.md"),
            (Fr, AskDefault) => include_str!("../prompts/previous/fr/ask-default.md"),
        }
    }

    /// The current built-in text for a stored prompt that still holds, unedited, the built-in
    /// text of an earlier version (same preset, either language); `None` when the user changed
    /// it or it is already current.
    pub fn upgrade(preset_key: &str, stored: &str) -> Option<&'static str> {
        let which = PromptTemplate::ALL
            .into_iter()
            .find(|t| t.preset_key() == preset_key)?;
        [PromptLang::Fr, PromptLang::En]
            .into_iter()
            .find(|&lang| stored.trim() == Self::previous(lang, which).trim())
            .map(|lang| Self::get(lang, which))
    }

    /// Internal prompt used to condense one part of a long transcript.
    pub fn condense(lang: PromptLang) -> &'static str {
        match lang {
            PromptLang::En => include_str!("../prompts/en/condense.md"),
            PromptLang::Fr => include_str!("../prompts/fr/condense.md"),
        }
    }
}

/// Kind of a seeded prompt (mirrors the storage `PromptKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedKind {
    /// Meeting summary.
    Summary,
    /// Meeting merge.
    Merge,
    /// Question about meetings.
    Ask,
}

/// A prompt to pass to the storage `upsert_seed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seed {
    /// Prompt kind.
    pub kind: SeedKind,
    /// Stable preset key.
    pub preset_key: &'static str,
    /// i18n key of the display name.
    pub name_key: &'static str,
    /// Prompt text.
    pub body: &'static str,
    /// Default prompts cannot be deleted.
    pub is_default: bool,
}

/// All prompts to seed on first launch, in the given language.
pub fn seeds(lang: PromptLang) -> Vec<Seed> {
    PromptTemplate::ALL
        .iter()
        .map(|&t| Seed {
            kind: t.kind(),
            preset_key: t.preset_key(),
            name_key: t.name_key(),
            body: DefaultPrompts::get(lang, t),
            is_default: t.is_default(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_is_non_empty_in_both_languages() {
        for t in PromptTemplate::ALL {
            for l in [PromptLang::En, PromptLang::Fr] {
                assert!(DefaultPrompts::get(l, t).trim().len() > 100, "{t:?} {l:?}");
            }
            assert_ne!(
                DefaultPrompts::get(PromptLang::En, t),
                DefaultPrompts::get(PromptLang::Fr, t)
            );
        }
        assert!(!DefaultPrompts::condense(PromptLang::En).is_empty());
        assert!(!DefaultPrompts::condense(PromptLang::Fr).is_empty());
    }

    #[test]
    fn keys_are_stable_and_unique() {
        let keys: Vec<_> = PromptTemplate::ALL.iter().map(|t| t.preset_key()).collect();
        assert_eq!(
            keys,
            [
                "summary-default",
                "summary-client-report",
                "summary-team-standup",
                "summary-interview",
                "summary-lecture",
                "merge-default",
                "ask-default"
            ]
        );
        let mut names: Vec<_> = PromptTemplate::ALL.iter().map(|t| t.name_key()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 7);
    }

    #[test]
    fn unedited_old_prompts_are_upgraded_in_their_language() {
        for t in PromptTemplate::ALL {
            for lang in [PromptLang::En, PromptLang::Fr] {
                let old = DefaultPrompts::previous(lang, t);
                let new = DefaultPrompts::get(lang, t);
                assert_ne!(old.trim(), new.trim(), "{t:?} {lang:?}");
                assert_eq!(DefaultPrompts::upgrade(t.preset_key(), old), Some(new));
                // Already current, or edited by the user: left alone.
                assert_eq!(DefaultPrompts::upgrade(t.preset_key(), new), None);
                let edited = format!("{old}\nAlways answer in bullet points.");
                assert_eq!(DefaultPrompts::upgrade(t.preset_key(), &edited), None);
            }
        }
        assert_eq!(DefaultPrompts::upgrade("unknown", "x"), None);
    }

    #[test]
    fn built_in_prompts_forbid_speaker_labels() {
        for t in PromptTemplate::ALL {
            assert!(DefaultPrompts::get(PromptLang::Fr, t).contains("« Personne 1 »"));
            assert!(DefaultPrompts::get(PromptLang::En, t).contains("\"Person 1\""));
        }
    }

    #[test]
    fn seeds_shape() {
        let s = seeds(PromptLang::Fr);
        assert_eq!(s.len(), 7);
        assert_eq!(s.iter().filter(|x| x.kind == SeedKind::Summary).count(), 5);
        assert_eq!(s.iter().filter(|x| x.is_default).count(), 3);
        assert!(s.iter().any(|x| x.kind == SeedKind::Merge && x.is_default));
        assert!(s.iter().any(|x| x.kind == SeedKind::Ask && x.is_default));
    }
}
