//! Merging the words of overlapping audio windows.
//!
//! In the overlap between window A and the next window B, both windows usually heard the
//! same words. We align A's last words with B's first words (longest common run of
//! normalized words), keep A up to the end of the run, then continue with B. B tends to
//! capitalise its first words as if a sentence started there, so A's version wins.
//! Without an alignment we split at the middle of the overlap.

use crate::tokenizer::Word;

/// Words of one window, with the window's time span (absolute milliseconds).
#[derive(Debug, Clone, PartialEq)]
pub struct WindowWords {
    pub start_ms: u64,
    pub end_ms: u64,
    pub words: Vec<Word>,
}

/// Extra time around the overlap where words may still be duplicates (timestamps are ±1 frame).
const SLACK_MS: u64 = 400;

fn midpoint(w: &Word) -> u64 {
    w.start_ms + w.end_ms.saturating_sub(w.start_ms) / 2
}

fn normalize(text: &str) -> String {
    text.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

fn trim_end_punct(text: &str) -> &str {
    text.trim_end_matches(|c: char| !c.is_alphanumeric())
}

fn end_punct(text: &str) -> &str {
    &text[trim_end_punct(text).len()..]
}

/// Same word, allowing a cut-off or inflected ending (e.g. "fournisseur" / "fournisseurs").
fn same_word(a: &Word, b: &Word) -> bool {
    let (a, b) = (normalize(&a.text), normalize(&b.text));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let (short, long) = if a.chars().count() <= b.chars().count() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    short.chars().count() >= 4
        && long.starts_with(short.as_str())
        && long.chars().count() - short.chars().count() <= 2
}

/// Longest run `tail[i..i+len] ≈ head[j..j+len]`; returns (i, j, len).
fn longest_common_run(tail: &[Word], head: &[Word]) -> Option<(usize, usize, usize)> {
    let mut best: Option<(usize, usize, usize)> = None;
    for i in 0..tail.len() {
        for j in 0..head.len() {
            let mut len = 0;
            while i + len < tail.len()
                && j + len < head.len()
                && same_word(&tail[i + len], &head[j + len])
            {
                len += 1;
            }
            if len > 0 && best.is_none_or(|(_, _, b)| len > b) {
                best = Some((i, j, len));
            }
        }
    }
    best
}

/// Merges consecutive windows ordered by start time.
pub fn stitch(windows: &[WindowWords]) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut prev_end: Option<u64> = None;
    for win in windows {
        match prev_end {
            Some(prev_end) if win.start_ms < prev_end => {
                let zone_start = win.start_ms.saturating_sub(SLACK_MS);
                let zone_end = prev_end + SLACK_MS;
                let tail_from = out
                    .iter()
                    .rposition(|w| w.end_ms <= zone_start)
                    .map_or(0, |i| i + 1);
                let head_to = win
                    .words
                    .iter()
                    .position(|w| w.start_ms >= zone_end)
                    .unwrap_or(win.words.len());
                match longest_common_run(&out[tail_from..], &win.words[..head_to]) {
                    Some((i, j, len)) => {
                        // Keep A's version of the shared words (the cut sits in a pause, so A
                        // heard them in context), then continue with B.
                        let a_last = out.len() - 1;
                        out.truncate(tail_from + i + len);
                        // A's final word sits right at its cut, where punctuation is a guess:
                        // keep A's spelling with B's trailing punctuation.
                        if tail_from + i + len - 1 == a_last {
                            let b_word = &win.words[j + len - 1].text;
                            if let Some(last) = out.last_mut() {
                                last.text =
                                    format!("{}{}", trim_end_punct(&last.text), end_punct(b_word));
                            }
                        }
                        out.extend_from_slice(&win.words[j + len..]);
                    }
                    None => {
                        let mid = (win.start_ms + prev_end) / 2;
                        out.retain(|w| midpoint(w) < mid);
                        out.extend(win.words.iter().filter(|w| midpoint(w) >= mid).cloned());
                    }
                }
            }
            _ => out.extend_from_slice(&win.words),
        }
        prev_end = Some(win.end_ms);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, s: u64, e: u64) -> Word {
        Word {
            text: text.into(),
            start_ms: s,
            end_ms: e,
        }
    }

    fn texts(words: &[Word]) -> Vec<&str> {
        words.iter().map(|w| w.text.as_str()).collect()
    }

    fn win(start: u64, end: u64, words: Vec<Word>) -> WindowWords {
        WindowWords {
            start_ms: start,
            end_ms: end,
            words,
        }
    }

    #[test]
    fn overlapping_words_appear_once() {
        let a = win(
            0,
            10_000,
            vec![
                w("un", 8_000, 8_400),
                w("tableau", 8_500, 9_000),
                w("avec", 9_200, 9_500),
                w("les", 9_700, 10_000),
            ],
        );
        let b = win(
            9_000,
            20_000,
            vec![
                w("avec", 9_200, 9_500),
                w("les", 9_700, 9_900),
                w("dates", 10_000, 10_400),
            ],
        );
        assert_eq!(
            texts(&stitch(&[a, b])),
            vec!["un", "tableau", "avec", "les", "dates"]
        );
    }

    #[test]
    fn shared_words_keep_the_first_window_version() {
        let a = win(
            0,
            10_000,
            vec![w("du", 9_000, 9_200), w("fournisseur.", 9_300, 10_000)],
        );
        let b = win(
            9_000,
            20_000,
            vec![w("Fournisseurs.", 9_300, 9_900), w("Nous", 10_200, 10_400)],
        );
        assert_eq!(texts(&stitch(&[a, b])), vec!["du", "fournisseur.", "Nous"]);
    }

    #[test]
    fn punctuation_and_case_are_ignored() {
        let a = win(
            0,
            10_000,
            vec![w("la", 9_100, 9_300), w("discussion.", 9_400, 9_900)],
        );
        let b = win(
            9_000,
            20_000,
            vec![
                w("La", 9_100, 9_300),
                w("discussion,", 9_400, 9_900),
                w("Marie", 10_100, 10_500),
            ],
        );
        assert_eq!(
            texts(&stitch(&[a, b])),
            vec!["la", "discussion,", "Marie"]
        );
        // When the shared word is A's last word, B's punctuation wins.
        let a2 = win(0, 10_000, vec![w("bureau.", 9_400, 9_900)]);
        let b2 = win(
            9_000,
            20_000,
            vec![w("bureau,", 9_400, 9_900), w("en", 10_100, 10_200)],
        );
        assert_eq!(texts(&stitch(&[a2, b2])), vec!["bureau,", "en"]);
    }

    #[test]
    fn non_overlapping_windows_concatenate() {
        let a = win(0, 10_000, vec![w("un", 1_000, 1_200)]);
        let b = win(10_000, 20_000, vec![w("un", 11_000, 11_200)]);
        assert_eq!(texts(&stitch(&[a, b])), vec!["un", "un"]);
    }

    #[test]
    fn no_alignment_splits_at_the_middle() {
        let a = win(
            0,
            10_000,
            vec![w("alpha", 8_000, 8_500), w("beta", 9_100, 9_300)],
        );
        let b = win(
            9_000,
            20_000,
            vec![w("gamma", 9_700, 9_900), w("delta", 10_500, 10_900)],
        );
        assert_eq!(
            texts(&stitch(&[a, b])),
            vec!["alpha", "beta", "gamma", "delta"]
        );
    }

    #[test]
    fn short_words_need_exact_match() {
        assert!(!same_word(&w("le", 0, 1), &w("les", 0, 1)));
        assert!(same_word(
            &w("fournisseur", 0, 1),
            &w("Fournisseurs.", 0, 1)
        ));
    }
}
