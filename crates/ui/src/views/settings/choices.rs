//! Pure mappings used by the settings pages.

use cv_domain::settings::SummaryLanguage;
use cv_i18n::Lang;
use cv_llm::{PromptLang, PromptTemplate};
use cv_storage::PromptKind;

/// Languages offered for summaries: the setting value and the i18n key of its name.
pub const SUMMARY_LANGUAGES: [(&str, &str); 7] = [
    ("fr", "lang-name-fr"),
    ("en", "lang-name-en"),
    ("de", "lang-name-de"),
    ("es", "lang-name-es"),
    ("it", "lang-name-it"),
    ("nl", "lang-name-nl"),
    ("pt", "lang-name-pt"),
];

/// Setting value for a language code of [`SUMMARY_LANGUAGES`].
pub fn summary_language_from_code(code: &str) -> Option<SummaryLanguage> {
    SUMMARY_LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(c, _)| SummaryLanguage::Code((*c).to_owned()))
}

/// i18n key of the name of a summary language, `None` for an unknown code.
pub fn summary_language_key(language: &SummaryLanguage) -> Option<&'static str> {
    match language {
        SummaryLanguage::SameAsMeeting => Some("settings-summary-language-same"),
        SummaryLanguage::Code(code) => SUMMARY_LANGUAGES
            .iter()
            .find(|(c, _)| c == code)
            .map(|(_, key)| *key),
    }
}

/// Built-in template a stored prompt was seeded from.
pub fn template_for_preset(preset_key: &str) -> Option<PromptTemplate> {
    PromptTemplate::ALL
        .into_iter()
        .find(|t| t.preset_key() == preset_key)
}

/// Template used to fill a new prompt of the given kind.
pub fn starter_template(kind: PromptKind) -> PromptTemplate {
    match kind {
        PromptKind::Summary => PromptTemplate::SummaryDefault,
        PromptKind::Merge => PromptTemplate::MergeDefault,
        PromptKind::Ask => PromptTemplate::AskDefault,
    }
}

pub fn prompt_lang(lang: Lang) -> PromptLang {
    match lang {
        Lang::En => PromptLang::En,
        Lang::Fr => PromptLang::Fr,
    }
}

/// Adds or removes a language code; the last remaining language is never removed.
/// Returns whether the list changed.
pub fn toggle_language(list: &mut Vec<String>, code: &str, on: bool) -> bool {
    let present = list.iter().any(|c| c == code);
    if on && !present {
        list.push(code.to_owned());
        true
    } else if !on && present && list.len() > 1 {
        list.retain(|c| c != code);
        true
    } else {
        false
    }
}

/// The public link of the About section, only when one is configured.
pub fn public_url(url: &str) -> Option<&str> {
    let url = url.trim();
    (!url.is_empty()).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_language_mapping() {
        assert_eq!(
            summary_language_from_code("fr"),
            Some(SummaryLanguage::Code("fr".to_owned()))
        );
        assert_eq!(summary_language_from_code("xx"), None);
        assert_eq!(
            summary_language_key(&SummaryLanguage::Code("nl".to_owned())),
            Some("lang-name-nl")
        );
        assert_eq!(
            summary_language_key(&SummaryLanguage::SameAsMeeting),
            Some("settings-summary-language-same")
        );
        assert_eq!(
            summary_language_key(&SummaryLanguage::Code("xx".to_owned())),
            None
        );
        // Every offered code maps back to itself.
        for (code, key) in SUMMARY_LANGUAGES {
            let language = summary_language_from_code(code).unwrap();
            assert_eq!(summary_language_key(&language), Some(key));
        }
    }

    #[test]
    fn preset_key_to_template() {
        for template in PromptTemplate::ALL {
            assert_eq!(template_for_preset(template.preset_key()), Some(template));
        }
        assert_eq!(template_for_preset("nope"), None);
        assert_eq!(
            template_for_preset("summary-client-report"),
            Some(PromptTemplate::SummaryClientReport)
        );
    }

    #[test]
    fn starter_templates_match_kind() {
        assert_eq!(
            starter_template(PromptKind::Merge),
            PromptTemplate::MergeDefault
        );
        assert_eq!(
            starter_template(PromptKind::Summary),
            PromptTemplate::SummaryDefault
        );
    }

    #[test]
    fn language_toggle_keeps_at_least_one() {
        let mut list = vec!["fr".to_owned(), "en".to_owned()];
        assert!(toggle_language(&mut list, "fr", false));
        assert_eq!(list, ["en"]);
        assert!(!toggle_language(&mut list, "en", false));
        assert!(toggle_language(&mut list, "fr", true));
        assert!(!toggle_language(&mut list, "fr", true));
        assert_eq!(list, ["en", "fr"]);
    }

    #[test]
    fn public_url_only_when_set() {
        assert_eq!(public_url(""), None);
        assert_eq!(public_url("  "), None);
        assert_eq!(
            public_url(" https://example.org "),
            Some("https://example.org")
        );
    }
}
