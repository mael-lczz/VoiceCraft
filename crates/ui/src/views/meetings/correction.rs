//! Corrections of transcript lines: spotting the word (or short group of words) the user
//! changed, so it can be offered to the vocabulary ("Cravoïs" → "VoiceCraft").

/// Most words on either side of a change offered to the vocabulary.
const MAX_WORDS: usize = 3;

/// Strips the punctuation around a word ("«VoiceCraft»," → "VoiceCraft").
fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric())
}

/// The single change between `old` and `new`, as (what was heard, what it should be), when the
/// user replaced one short run of words (at most three on each side) and nothing else. Changes
/// of punctuation alone, additions and removals are not vocabulary.
pub fn single_change(old: &str, new: &str) -> Option<(String, String)> {
    let a: Vec<&str> = old
        .split_whitespace()
        .map(bare)
        .filter(|w| !w.is_empty())
        .collect();
    let b: Vec<&str> = new
        .split_whitespace()
        .map(bare)
        .filter(|w| !w.is_empty())
        .collect();
    let same = |x: &str, y: &str| x == y;
    let prefix = a.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
    let rest = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(rest)
        .take_while(|(x, y)| same(x, y))
        .count();
    let heard = &a[prefix..a.len() - suffix];
    let meant = &b[prefix..b.len() - suffix];
    if heard.is_empty() || meant.is_empty() || heard.len() > MAX_WORDS || meant.len() > MAX_WORDS {
        return None;
    }
    let (heard, meant) = (heard.join(" "), meant.join(" "));
    // A word that only lost or gained letters at random is fine; but not a mere number swap.
    if heard.chars().all(|c| c.is_ascii_digit()) && meant.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((heard, meant))
}

#[cfg(test)]
mod tests {
    use super::single_change;

    fn pair(a: &str, b: &str) -> Option<(String, String)> {
        Some((a.to_owned(), b.to_owned()))
    }

    #[test]
    fn finds_one_replaced_word_or_short_group() {
        assert_eq!(
            single_change("on teste Cravoïs demain", "on teste VoiceCraft demain"),
            pair("Cravoïs", "VoiceCraft")
        );
        assert_eq!(
            single_change(
                "call with Jean Marc tomorrow.",
                "call with Jean-Marc tomorrow."
            ),
            pair("Jean Marc", "Jean-Marc")
        );
        assert_eq!(
            single_change("I use voice craft.", "I use VoiceCraft."),
            pair("voice craft", "VoiceCraft")
        );
        // At the very start or end of the line, with punctuation around.
        assert_eq!(
            single_change("Cravoïs, c'est prêt.", "VoiceCraft, c'est prêt."),
            pair("Cravoïs", "VoiceCraft")
        );
        assert_eq!(
            single_change("on parle de cravoïs", "on parle de VoiceCraft !"),
            pair("cravoïs", "VoiceCraft")
        );
        // Only the capitals changed: still worth remembering.
        assert_eq!(
            single_change("the voicecraft app", "the VoiceCraft app"),
            pair("voicecraft", "VoiceCraft")
        );
    }

    #[test]
    fn ignores_everything_else() {
        assert_eq!(single_change("same text", "same text"), None);
        assert_eq!(single_change("hello there", "hello, there!"), None);
        assert_eq!(single_change("we go", "we go now"), None);
        assert_eq!(single_change("we go now", "we go"), None);
        assert_eq!(
            single_change("one two three four five", "six seven eight nine ten"),
            None
        );
        assert_eq!(
            single_change("it costs 12 euros", "it costs 15 euros"),
            None
        );
        assert_eq!(single_change("", "word"), None);
    }
}
