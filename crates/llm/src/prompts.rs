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
    fn seeds_shape() {
        let s = seeds(PromptLang::Fr);
        assert_eq!(s.len(), 7);
        assert_eq!(s.iter().filter(|x| x.kind == SeedKind::Summary).count(), 5);
        assert_eq!(s.iter().filter(|x| x.is_default).count(), 3);
        assert!(s.iter().any(|x| x.kind == SeedKind::Merge && x.is_default));
        assert!(s.iter().any(|x| x.kind == SeedKind::Ask && x.is_default));
    }
}
