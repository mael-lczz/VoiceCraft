//! SentencePiece vocabulary: token ids → text with word timestamps.

use std::collections::HashMap;

/// Word-start markers: SentencePiece's `▁`, or a plain space (used by the Parakeet vocabulary file).
const WORD_START: [char; 2] = ['\u{2581}', ' '];

/// A word and its time span in milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// A vocabulary loaded from the model's JSON file (`{"id": "piece"}`).
#[derive(Debug, Clone)]
pub struct Vocabulary {
    pieces: Vec<String>,
}

/// Vocabulary loading error.
#[derive(Debug, thiserror::Error)]
pub enum VocabError {
    #[error("invalid vocabulary JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid vocabulary id `{0}`")]
    BadId(String),
}

impl Vocabulary {
    /// Parses the JSON vocabulary.
    pub fn from_json(json: &str) -> Result<Self, VocabError> {
        let map: HashMap<String, String> = serde_json::from_str(json)?;
        let mut pieces = vec![String::new(); map.len()];
        for (id, piece) in map {
            let i: usize = id.parse().map_err(|_| VocabError::BadId(id.clone()))?;
            if i >= pieces.len() {
                pieces.resize(i + 1, String::new());
            }
            pieces[i] = piece;
        }
        Ok(Self { pieces })
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    /// True when empty.
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    fn piece(&self, id: u32) -> Option<&str> {
        let p = self.pieces.get(id as usize)?;
        let special = p.starts_with('<') && p.ends_with('>') && p.len() > 2;
        (!special && !p.is_empty()).then_some(p.as_str())
    }

    /// Groups tokens into words. `times_ms[i]` is the start time of `ids[i]`;
    /// `frame_ms` is the duration of one encoder frame (used for the last word's end).
    pub fn words(&self, ids: &[u32], times_ms: &[u64], frame_ms: u64) -> Vec<Word> {
        let mut words: Vec<Word> = Vec::new();
        // A bare word-start piece (just "▁" or " ") means the next piece starts a new word.
        let mut boundary = false;
        for (&id, &t) in ids.iter().zip(times_ms) {
            let Some(piece) = self.piece(id) else {
                continue;
            };
            let starts_word = boundary || piece.starts_with(WORD_START);
            let text = piece.trim_start_matches(WORD_START);
            if text.is_empty() {
                boundary = true;
                continue;
            }
            boundary = false;
            match words.last_mut() {
                Some(w) if !starts_word => {
                    w.text.push_str(text);
                    w.end_ms = t + frame_ms;
                }
                _ => words.push(Word {
                    text: text.to_owned(),
                    start_ms: t,
                    end_ms: t + frame_ms,
                }),
            }
        }
        words
    }
}

/// Joins words with single spaces.
pub fn join_words(words: &[Word]) -> String {
    let mut out = String::new();
    for w in words {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vocab() -> Vocabulary {
        Vocabulary::from_json(
            r#"{"0":"<unk>","1":"▁Bon","2":"jour","3":" le","4":"▁monde","5":".","6":"<|endoftext|>"}"#,
        )
        .expect("vocab")
    }

    #[test]
    fn builds_words_and_timestamps() {
        let v = vocab();
        let w = v.words(
            &[1, 2, 3, 4, 5, 6, 0],
            &[0, 80, 160, 240, 320, 400, 480],
            80,
        );
        assert_eq!(join_words(&w), "Bonjour le monde.");
        assert_eq!(
            w[0],
            Word {
                text: "Bonjour".into(),
                start_ms: 0,
                end_ms: 160
            }
        );
        assert_eq!(w[2].end_ms, 400);
    }

    #[test]
    fn unknown_ids_and_specials_are_dropped() {
        let v = vocab();
        let w = v.words(&[9999, 6, 3], &[0, 0, 0], 80);
        assert_eq!(join_words(&w), "le");
    }

    #[test]
    fn bare_space_piece_starts_a_new_word() {
        let v = Vocabulary::from_json(r#"{"0":"▁rivière","1":".","2":" ","3":"À","4":"9"}"#)
            .expect("vocab");
        let w = v.words(&[0, 1, 2, 3, 4], &[0, 80, 160, 240, 320], 80);
        assert_eq!(join_words(&w), "rivière. À9");
    }

    #[test]
    fn bad_id_is_an_error() {
        assert!(Vocabulary::from_json(r#"{"x":"a"}"#).is_err());
    }
}
