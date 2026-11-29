//! Tidying meeting lines like dictations: vocabulary replacements, light clean-up (English and
//! French hesitations, words said twice) and French spacing. No voice commands in meetings
//! ("comma" said in a meeting is a word), no AI and no numbers rewriting.

use cv_dictation::{PostOptions, postprocess};

use super::{Services, lang};

/// The settings and vocabulary read once for one meeting, file or re-transcription.
#[derive(Debug, Clone, Default)]
pub struct Tidy {
    vocabulary: Vec<(String, String)>,
    languages: Vec<String>,
    light_cleanup: bool,
}

impl Tidy {
    pub fn new(sv: &Services) -> Self {
        let settings = sv.settings();
        Self {
            vocabulary: sv
                .storage
                .list_vocab()
                .map(|v| v.into_iter().map(|e| (e.phrase, e.replacement)).collect())
                .unwrap_or_default(),
            languages: settings.dictation.dictation_languages.clone(),
            light_cleanup: settings.dictation.light_cleanup,
        }
    }

    /// The line as it will be saved.
    pub fn line(&self, raw: &str) -> String {
        let opts = PostOptions {
            language: lang::guess(raw, &self.languages),
            light_cleanup: self.light_cleanup,
            voice_commands: false,
            vocabulary: &self.vocabulary,
            french_typography: true,
        };
        postprocess(raw, &opts)
    }
}

#[cfg(test)]
mod tests {
    use super::Tidy;

    #[test]
    fn applies_vocabulary_and_clean_up_but_no_voice_commands() {
        let tidy = Tidy {
            vocabulary: vec![("cravoïs".into(), "VoiceCraft".into())],
            languages: vec!["fr".into(), "en".into()],
            light_cleanup: true,
        };
        assert_eq!(
            tidy.line("euh on teste le le logiciel cravoïs"),
            "On teste le logiciel VoiceCraft"
        );
        assert_eq!(
            tidy.line("put a comma here please"),
            "put a comma here please"
        );
        let off = Tidy {
            light_cleanup: false,
            ..tidy
        };
        assert_eq!(off.line("euh cravoïs"), "euh VoiceCraft");
    }
}
