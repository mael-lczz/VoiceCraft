//! Transcription of audio longer than one engine window.

use cv_audio::segment::{Span, plan_segments};

use crate::parakeet::{Parakeet, ParakeetError, SAMPLE_RATE, WINDOW_SAMPLES};
use crate::stitch::{WindowWords, stitch};
use crate::tokenizer::Word;

/// Overlap between consecutive windows: 1 s (D22).
pub const OVERLAP_SAMPLES: usize = 16_000;
/// Cuts are searched in the last 3 s of a window.
pub const SEARCH_SAMPLES: usize = 48_000;

/// Something that transcribes one window of 16 kHz mono audio.
pub trait WindowTranscriber {
    type Error;

    /// Word times are absolute: relative to the window start plus `offset_ms`.
    fn transcribe_window(
        &mut self,
        samples: &[f32],
        offset_ms: u64,
    ) -> Result<Vec<Word>, Self::Error>;
}

impl WindowTranscriber for Parakeet {
    type Error = ParakeetError;

    fn transcribe_window(
        &mut self,
        samples: &[f32],
        offset_ms: u64,
    ) -> Result<Vec<Word>, Self::Error> {
        Parakeet::transcribe_window(self, samples, offset_ms)
    }
}

fn samples_to_ms(samples: usize) -> u64 {
    samples as u64 * 1000 / u64::from(SAMPLE_RATE)
}

/// Transcribes any length of 16 kHz mono audio, splitting it into windows when needed.
pub fn transcribe_long<T: WindowTranscriber>(
    t: &mut T,
    samples_16k: &[f32],
) -> Result<Vec<Word>, T::Error> {
    if samples_16k.len() <= WINDOW_SAMPLES {
        return t.transcribe_window(samples_16k, 0);
    }
    let spans: Vec<Span> =
        plan_segments(samples_16k, WINDOW_SAMPLES, OVERLAP_SAMPLES, SEARCH_SAMPLES);
    let mut windows = Vec::with_capacity(spans.len());
    for span in spans {
        let start_ms = samples_to_ms(span.start);
        let words = t.transcribe_window(&samples_16k[span.start..span.end], start_ms)?;
        windows.push(WindowWords {
            start_ms,
            end_ms: samples_to_ms(span.end),
            words,
        });
    }
    Ok(stitch(&windows))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One word per full second of audio, named by its absolute second index.
    struct Fake {
        calls: usize,
    }

    impl WindowTranscriber for Fake {
        type Error = std::convert::Infallible;

        fn transcribe_window(
            &mut self,
            samples: &[f32],
            offset_ms: u64,
        ) -> Result<Vec<Word>, Self::Error> {
            self.calls += 1;
            let first = offset_ms.div_ceil(1000);
            let mut words = Vec::new();
            let mut sec = first;
            // Absolute second `sec` occupies [sec*1000, sec*1000+1000) ms.
            while sec * 1000 + 1000 <= offset_ms + samples.len() as u64 / 16 {
                words.push(Word {
                    text: sec.to_string(),
                    start_ms: sec * 1000 + 100,
                    end_ms: sec * 1000 + 900,
                });
                sec += 1;
            }
            Ok(words)
        }
    }

    fn noise(n: usize) -> Vec<f32> {
        let mut seed = 1u32;
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 16) as f32 / 32_768.0 - 1.0) * 0.3
            })
            .collect()
    }

    #[test]
    fn short_audio_is_one_window() {
        let mut f = Fake { calls: 0 };
        let words = transcribe_long(&mut f, &noise(160_000)).unwrap_or_default();
        assert_eq!(f.calls, 1);
        assert_eq!(words.len(), 10);
    }

    #[test]
    fn long_audio_has_each_second_once_in_order() {
        let mut f = Fake { calls: 0 };
        let audio = noise(16_000 * 100);
        let words = transcribe_long(&mut f, &audio).unwrap_or_default();
        assert!(f.calls > 1);
        let got: Vec<u64> = words.iter().filter_map(|w| w.text.parse().ok()).collect();
        let want: Vec<u64> = (0..100).collect();
        assert_eq!(got, want);
    }
}
