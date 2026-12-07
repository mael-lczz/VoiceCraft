//! Models that reason before answering (DeepSeek R1, Qwen 3, Magistral served by Ollama or by an
//! OpenAI-compatible server…) can put their reasoning in the answer text, between `<think>` and
//! `</think>`. Only the answer is wanted: [`ThinkFilter`] drops what is between the two tags,
//! even when a tag arrives split over several streamed pieces.

const OPEN: &str = "<think>";
const CLOSE: &str = "</think>";

/// Removes `<think>…</think>` from a text that arrives in pieces.
#[derive(Debug, Default)]
pub struct ThinkFilter {
    /// Inside a `<think>` block.
    thinking: bool,
    /// The end of the last piece, kept while it may be the start of a tag.
    pending: String,
}

impl ThinkFilter {
    /// Takes the next piece; returns the answer text it contains (possibly empty).
    pub fn push(&mut self, piece: &str) -> String {
        let mut text = std::mem::take(&mut self.pending);
        text.push_str(piece);
        let mut out = String::new();
        loop {
            let tag = if self.thinking { CLOSE } else { OPEN };
            if let Some(at) = text.find(tag) {
                if !self.thinking {
                    out.push_str(&text[..at]);
                }
                text.drain(..at + tag.len());
                self.thinking = !self.thinking;
                continue;
            }
            // The end may be the beginning of the tag: keep it for the next piece.
            let keep = (1..tag.len())
                .rev()
                .find(|n| {
                    text.len() >= *n
                        && text.is_char_boundary(text.len() - n)
                        && tag.starts_with(&text[text.len() - n..])
                })
                .unwrap_or(0);
            let cut = text.len() - keep;
            if !self.thinking {
                out.push_str(&text[..cut]);
            }
            self.pending = text[cut..].to_owned();
            return out;
        }
    }

    /// End of the stream: what was held back (a lone `<thi` is ordinary text).
    pub fn finish(&mut self) -> String {
        let rest = std::mem::take(&mut self.pending);
        if self.thinking { String::new() } else { rest }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(pieces: &[&str]) -> String {
        let mut f = ThinkFilter::default();
        let mut out: String = pieces.iter().map(|p| f.push(p)).collect();
        out.push_str(&f.finish());
        out
    }

    #[test]
    fn drops_the_reasoning_even_split_across_pieces() {
        assert_eq!(run(&["<think>hmm</think>Bonjour"]), "Bonjour");
        assert_eq!(
            run(&["<th", "ink>je réfléchis", "…</thi", "nk>\n\nRésumé : ok"]),
            "\n\nRésumé : ok"
        );
        assert_eq!(run(&["Avant <think>x</think> après"]), "Avant  après");
    }

    #[test]
    fn ordinary_text_is_untouched() {
        assert_eq!(
            run(&["a < b, ", "<thing> et <t", "ab>"]),
            "a < b, <thing> et <tab>"
        );
        assert_eq!(run(&["fin <thi"]), "fin <thi");
        assert_eq!(run(&["é", "à", "ç"]), "éàç");
    }
}
