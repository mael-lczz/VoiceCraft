//! Echo filter for meetings: with speakers (no headphones) the microphone also hears the other
//! participants, so their words would appear twice, once as "Them" (system audio, clean) and
//! once as "Me" (picked up by the microphone). A "Me" line is treated as echo when most of its
//! words are found in what "Them" said at the same moment.

/// Time margin around a line when looking for the matching "Them" lines.
pub const MARGIN_MS: i64 = 2_000;
/// Share of the "Me" words that must appear in the "Them" text.
const MIN_SHARE: f32 = 0.6;

/// Lower-case words without punctuation.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’')
        .map(|w| w.trim_matches(|c| c == '\'' || c == '’').to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether `mine` looks like an echo of `theirs` (the "Them" text around the same time).
pub fn is_echo(mine: &str, theirs: &str) -> bool {
    let mine = words(mine);
    let theirs = words(theirs);
    if mine.is_empty() || theirs.is_empty() {
        return false;
    }
    let found = mine.iter().filter(|w| theirs.contains(w)).count();
    let share = found as f32 / mine.len() as f32;
    // Very short lines ("oui", "d'accord") need a full match: they are often real answers.
    if mine.len() <= 2 {
        share >= 1.0
    } else {
        share >= MIN_SHARE
    }
}

/// Whether two time ranges overlap once widened by [`MARGIN_MS`].
pub fn near(a: (i64, i64), b: (i64, i64)) -> bool {
    a.0 - MARGIN_MS < b.1 && b.0 - MARGIN_MS < a.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_of_the_other_side_is_detected() {
        assert!(is_echo(
            "Bonjour shérif, je suis patient",
            "Bonjour shérif. Je suis patiente aujourd'hui."
        ));
        assert!(is_echo("C'est interdit.", "Non, c'est interdit !"));
    }

    #[test]
    fn real_answers_are_kept() {
        assert!(!is_echo(
            "D'accord, je t'envoie le budget demain",
            "Tu peux m'envoyer les chiffres ?"
        ));
        assert!(!is_echo("Oui, parfait", "Oui, on fait comme ça"));
        assert!(!is_echo("", "texte"));
    }

    #[test]
    fn short_lines_need_a_full_match() {
        assert!(is_echo("Ouais.", "Ouais, en quelque sorte."));
        assert!(!is_echo("Ouais, carrément", "Ouais, en quelque sorte."));
    }

    #[test]
    fn ranges_near_each_other() {
        assert!(near((10_000, 13_000), (14_500, 18_000)));
        assert!(!near((10_000, 13_000), (15_500, 18_000)));
    }
}
