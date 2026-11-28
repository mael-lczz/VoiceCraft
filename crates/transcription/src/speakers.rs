//! Speaker identification: voice embeddings (pyannote community-1 on Core ML) and online
//! clustering of the embeddings of one meeting.

use std::path::Path;

use cv_platform_macos::coreml::{ComputeUnits, CoreMlError, MlModel, TensorIn};

/// Samples in one embedding window (10 s at 16 kHz).
pub const WINDOW_SAMPLES: usize = 160_000;
const FBANK_SHAPE: [usize; 4] = [1, 1, 80, 998];
/// Number of per-frame weights the embedding model takes.
const WEIGHT_FRAMES: usize = 589;

/// Errors from the speaker embedding model.
#[derive(Debug, thiserror::Error)]
pub enum SpeakerError {
    #[error(transparent)]
    CoreMl(#[from] CoreMlError),
    #[error("unexpected model output: {0}")]
    Shape(String),
}

/// The FBank and Embedding Core ML models.
#[derive(Debug)]
pub struct SpeakerEmbedder {
    fbank: MlModel,
    embedding: MlModel,
}

impl SpeakerEmbedder {
    /// Loads both models from `dir` (the pinned revision folder).
    pub fn load(dir: &Path) -> Result<Self, SpeakerError> {
        let units = ComputeUnits::CpuAndNeuralEngine;
        Ok(Self {
            fbank: MlModel::load(&dir.join("FBank.mlmodelc"), units)?,
            embedding: MlModel::load(&dir.join("Embedding.mlmodelc"), units)?,
        })
    }

    /// L2-normalised voice embedding of 16 kHz mono audio. Uses the first 10 s; for longer
    /// audio the first and last 10 s windows are embedded and averaged.
    pub fn embed(&mut self, samples: &[f32]) -> Result<Vec<f32>, SpeakerError> {
        let windows = windows_of(samples);
        let mut sum: Vec<f32> = Vec::new();
        for w in &windows {
            let e = self.embed_window(w)?;
            if sum.is_empty() {
                sum = e;
            } else if sum.len() == e.len() {
                sum.iter_mut().zip(&e).for_each(|(a, b)| *a += b);
            }
        }
        normalize(&mut sum);
        Ok(sum)
    }

    fn embed_window(&mut self, samples: &[f32]) -> Result<Vec<f32>, SpeakerError> {
        let n = samples.len().min(WINDOW_SAMPLES);
        let mut audio = vec![0f32; WINDOW_SAMPLES];
        audio[..n].copy_from_slice(&samples[..n]);
        let fb = self.fbank.predict(&[(
            "audio",
            TensorIn::F32 {
                shape: &[1, 1, WINDOW_SAMPLES],
                data: &audio,
            },
        )])?;
        let feats = fb.f32("fbank_features")?;
        if feats.shape != FBANK_SHAPE {
            return Err(SpeakerError::Shape(format!("fbank {:?}", feats.shape)));
        }
        let weights = frame_weights(n);
        let out = self.embedding.predict(&[
            (
                "fbank_features",
                TensorIn::F32 {
                    shape: &feats.shape,
                    data: &feats.data,
                },
            ),
            (
                "weights",
                TensorIn::F32 {
                    shape: &[1, WEIGHT_FRAMES],
                    data: &weights,
                },
            ),
        ])?;
        let mut e = out.f32("embedding")?.data;
        if e.is_empty() {
            return Err(SpeakerError::Shape("empty embedding".to_owned()));
        }
        normalize(&mut e);
        Ok(e)
    }
}

/// The windows to embed: the whole clip when it fits, else its first and last 10 s.
fn windows_of(samples: &[f32]) -> Vec<&[f32]> {
    if samples.len() <= WINDOW_SAMPLES {
        vec![samples]
    } else {
        vec![
            &samples[..WINDOW_SAMPLES],
            &samples[samples.len() - WINDOW_SAMPLES..],
        ]
    }
}

/// 1.0 for the frames covered by `real_samples` of audio, 0.0 for the padding.
fn frame_weights(real_samples: usize) -> Vec<f32> {
    let real = real_samples.min(WINDOW_SAMPLES);
    let frames = (real * WEIGHT_FRAMES).div_ceil(WINDOW_SAMPLES).max(1);
    (0..WEIGHT_FRAMES)
        .map(|i| if i < frames { 1.0 } else { 0.0 })
        .collect()
}

fn normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-9 {
        v.iter_mut().for_each(|x| *x /= norm);
    }
}

/// Cosine similarity of two embeddings (0.0 when lengths differ or a vector is null).
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na < 1e-9 || nb < 1e-9 {
        0.0
    } else {
        dot / (na * nb)
    }
}

/// A new embedding joins the most similar speaker when the cosine is at least this.
/// Measured with TTS voices (Thomas, Amélie, Daniel, Samantha; 10 samples): same voice
/// 0.90-0.93, different voices 0.23-0.50. Real voices overlap more, so the cut sits at 0.6.
pub const THRESHOLD: f32 = 0.6;
/// Segments shorter than this (ms) never create a speaker.
pub const MIN_NEW_SPEAKER_MS: u64 = 1_500;
/// Most speakers tracked in one meeting.
pub const MAX_SPEAKERS: usize = 10;

/// Online clustering of one meeting's voices.
#[derive(Debug, Default, Clone)]
pub struct SpeakerClusters {
    /// (sum of the normalised embeddings, count); the centroid is the normalised sum, and
    /// cosine similarity ignores the scale.
    speakers: Vec<(Vec<f32>, u32)>,
}

impl SpeakerClusters {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of speakers found so far.
    pub fn len(&self) -> usize {
        self.speakers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.speakers.is_empty()
    }

    /// Assigns a segment of `duration_ms` with `embedding` to a speaker (0-based), creating
    /// one when nothing is similar enough. `None` when a short segment has no speaker to join.
    pub fn assign(&mut self, embedding: &[f32], duration_ms: u64) -> Option<u32> {
        let best = self
            .speakers
            .iter()
            .enumerate()
            .map(|(i, (sum, _))| (i, cosine(sum, embedding)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let short = duration_ms < MIN_NEW_SPEAKER_MS;
        match best {
            Some((i, sim)) if sim >= THRESHOLD => {
                if !short {
                    self.absorb(i, embedding);
                }
                u32::try_from(i).ok()
            }
            Some((i, _)) if short || self.speakers.len() >= MAX_SPEAKERS => u32::try_from(i).ok(),
            _ if short => None,
            _ => {
                self.speakers.push((embedding.to_vec(), 1));
                u32::try_from(self.speakers.len() - 1).ok()
            }
        }
    }

    /// Adds a normalised embedding to the running mean of speaker `i`.
    fn absorb(&mut self, i: usize, embedding: &[f32]) {
        if let Some((sum, count)) = self.speakers.get_mut(i) {
            sum.iter_mut().zip(embedding).for_each(|(s, e)| *s += e);
            *count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(v: &[f32]) -> Vec<f32> {
        let mut v = v.to_vec();
        normalize(&mut v);
        v
    }

    #[test]
    fn weights_cover_real_audio_only() {
        let w = frame_weights(WINDOW_SAMPLES / 2);
        assert_eq!(w.len(), WEIGHT_FRAMES);
        assert_eq!(w.iter().filter(|x| **x > 0.5).count(), 295);
        assert!(frame_weights(WINDOW_SAMPLES * 2).iter().all(|x| *x > 0.5));
        assert_eq!(frame_weights(0).iter().filter(|x| **x > 0.5).count(), 1);
    }

    #[test]
    fn long_audio_uses_first_and_last_windows() {
        let audio = vec![0.0; WINDOW_SAMPLES * 2 + 5];
        let w = windows_of(&audio);
        assert_eq!(w.len(), 2);
        assert!(w.iter().all(|s| s.len() == WINDOW_SAMPLES));
        assert_eq!(windows_of(&audio[..1000]).len(), 1);
    }

    #[test]
    fn cosine_basics() {
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[1.0], &[1.0, 2.0]), 0.0);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
    }

    #[test]
    fn same_voice_joins_and_new_voice_creates() {
        let mut c = SpeakerClusters::new();
        let a = unit(&[1.0, 0.1, 0.0]);
        let a2 = unit(&[1.0, 0.0, 0.1]);
        let b = unit(&[0.0, 1.0, 0.0]);
        assert_eq!(c.assign(&a, 3000), Some(0));
        assert_eq!(c.assign(&a2, 3000), Some(0));
        assert_eq!(c.assign(&b, 3000), Some(1));
        assert_eq!(c.assign(&a, 3000), Some(0));
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn short_segments_do_not_create_speakers() {
        let mut c = SpeakerClusters::new();
        let a = unit(&[1.0, 0.0]);
        let b = unit(&[0.0, 1.0]);
        assert_eq!(c.assign(&a, 800), None);
        assert!(c.is_empty());
        assert_eq!(c.assign(&a, 3000), Some(0));
        // Short and unlike anyone: nearest speaker.
        assert_eq!(c.assign(&b, 800), Some(0));
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn speakers_are_capped() {
        let mut c = SpeakerClusters::new();
        for i in 0..MAX_SPEAKERS + 3 {
            let mut v = vec![0.0; MAX_SPEAKERS + 3];
            v[i] = 1.0;
            let got = c.assign(&v, 5000);
            assert!(got.is_some());
        }
        assert_eq!(c.len(), MAX_SPEAKERS);
    }

    #[test]
    fn centroid_follows_the_members() {
        let mut c = SpeakerClusters::new();
        assert_eq!(c.assign(&unit(&[1.0, 0.0]), 3000), Some(0));
        // Drift slowly towards y: each step stays close to the running mean.
        for k in 1..=6 {
            let t = k as f32 * 0.15;
            assert_eq!(c.assign(&unit(&[1.0, t]), 3000), Some(0));
        }
        assert_eq!(c.len(), 1);
    }
}
