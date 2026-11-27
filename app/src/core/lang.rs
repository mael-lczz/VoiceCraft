//! Guessing the language of a dictation among the user's dictation languages.

const FR: &[&str] = &[
    "le", "la", "les", "des", "est", "et", "un", "une", "je", "tu", "nous", "vous", "pas", "que",
    "qui", "pour", "dans", "avec", "sur", "ce", "c'est", "du", "au", "mais", "très", "aussi",
];
const EN: &[&str] = &[
    "the", "and", "is", "are", "to", "of", "a", "you", "i", "we", "it", "that", "this", "with",
    "for", "on", "in", "not", "but", "be", "have", "was", "will", "please", "can",
];

/// Returns the most likely language code among `candidates` ("fr", "en"…), or the first one.
pub fn guess(text: &str, candidates: &[String]) -> Option<String> {
    match candidates {
        [] => None,
        [only] => Some(only.clone()),
        _ => {
            let words: Vec<String> = text
                .split(|c: char| !c.is_alphanumeric() && c != '\'')
                .filter(|w| !w.is_empty())
                .map(str::to_lowercase)
                .collect();
            let score = |list: &[&str]| words.iter().filter(|w| list.contains(&w.as_str())).count();
            let (fr, en) = (score(FR), score(EN));
            let pick = if fr > en {
                "fr"
            } else if en > fr {
                "en"
            } else {
                return candidates.first().cloned();
            };
            candidates
                .iter()
                .find(|c| c.as_str() == pick)
                .cloned()
                .or_else(|| candidates.first().cloned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs() -> Vec<String> {
        vec!["fr".into(), "en".into()]
    }

    #[test]
    fn detects_french_and_english() {
        assert_eq!(
            guess("Bonjour, je teste la dictée et c'est rapide.", &langs()).as_deref(),
            Some("fr")
        );
        assert_eq!(
            guess("Please send the report to Mark.", &langs()).as_deref(),
            Some("en")
        );
    }

    #[test]
    fn single_language_wins_and_ties_use_first() {
        assert_eq!(guess("hello", &["en".into()]).as_deref(), Some("en"));
        assert_eq!(guess("Lyon", &langs()).as_deref(), Some("fr"));
        assert_eq!(guess("x", &[]), None);
    }
}
