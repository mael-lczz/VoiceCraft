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
        let audio = fill_window(&samples[..n]);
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
        let weights = frame_weights(WINDOW_SAMPLES);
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

/// A full window of audio. A short clip is repeated rather than completed with silence: the
/// model normalises over the whole window, so silence changes the embedding so much that short
/// and long clips of the same person look like two people (measured on real lectures).
fn fill_window(samples: &[f32]) -> Vec<f32> {
    if samples.is_empty() {
        return vec![0.0; WINDOW_SAMPLES];
    }
    samples
        .iter()
        .copied()
        .cycle()
        .take(WINDOW_SAMPLES)
        .collect()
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
/// Measured on two real lectures (90 min each, one microphone in the room): clips of the same
/// person against their average 0.55-0.86 (median 0.75), the same person in two recordings 0.97
/// (averages), different people mostly below 0.4; text-to-speech voices: same 0.91-0.93,
/// different 0.09-0.33.
pub const THRESHOLD: f32 = 0.45;
/// Segments shorter than this (ms) never create a speaker.
pub const MIN_NEW_SPEAKER_MS: u64 = 1_500;
/// Once somebody is known, a new voice needs a clip this long (ms): short interjections and
/// noises are too uncertain while the meeting runs (they are sorted out at the end).
pub const MIN_OTHER_SPEAKER_MS: u64 = 4_000;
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
            Some((i, _)) if duration_ms < MIN_OTHER_SPEAKER_MS => u32::try_from(i).ok(),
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

/// Average similarity above which two groups of clips are one voice.
const LINK: f32 = 0.4;
/// Two groups whose averages are this close are the same person.
const SAME: f32 = 0.62;
/// Clips shorter than this (ms) do not shape the groups; they join one at the end.
const MIN_SHAPING_MS: u64 = 2_500;
/// Most clips compared two by two (the longest ones); the others join a group at the end.
const MAX_SHAPING: usize = 2_000;
/// A voice heard less than this share of the speech, within these bounds (ms), is not told
/// apart: its clips join the closest voice.
const MIN_SHARE: f32 = 0.02;
const MIN_TOTAL_MS: (u64, u64) = (4_000, 15_000);
/// Above this much speech (ms), one single clip is not enough to make a voice.
const SEVERAL_CLIPS_FROM_MS: u64 = 300_000;

/// Groups the voices of a finished meeting, with everything known (much steadier than the
/// answers given while it runs). `clips` are (embedding, duration in ms); returns the group of
/// each clip, groups numbered by first appearance.
pub fn group(clips: &[(&[f32], u64)]) -> Vec<usize> {
    if clips.is_empty() {
        return Vec::new();
    }
    let unit: Vec<Vec<f32>> = clips
        .iter()
        .map(|(e, _)| {
            let mut v = e.to_vec();
            normalize(&mut v);
            v
        })
        .collect();
    let mut shaping: Vec<usize> = (0..clips.len())
        .filter(|i| clips[*i].1 >= MIN_SHAPING_MS)
        .collect();
    if shaping.is_empty() {
        shaping = (0..clips.len()).collect();
    }
    shaping.sort_by_key(|i| std::cmp::Reverse(clips[*i].1));
    shaping.truncate(MAX_SHAPING);

    let mut groups: Vec<Vec<usize>> = link(&unit, &shaping);
    let average = |members: &[usize]| -> Vec<f32> {
        let mut sum = vec![0.0; unit[0].len()];
        for i in members {
            let weight = clips[*i].1 as f32;
            sum.iter_mut()
                .zip(&unit[*i])
                .for_each(|(s, x)| *s += x * weight);
        }
        normalize(&mut sum);
        sum
    };
    let mut centres: Vec<Vec<f32>> = groups.iter().map(|g| average(g)).collect();
    // Same person split in two (far and near the microphone…).
    loop {
        let mut best: Option<(f32, usize, usize)> = None;
        for i in 0..centres.len() {
            for j in 0..i {
                let s = cosine(&centres[i], &centres[j]);
                if s >= SAME && best.is_none_or(|(b, _, _)| s > b) {
                    best = Some((s, i, j));
                }
            }
        }
        let Some((_, i, j)) = best else { break };
        let moved = groups.swap_remove(i);
        centres.swap_remove(i);
        groups[j].extend(moved);
        centres[j] = average(&groups[j]);
    }
    let length = |members: &[usize]| members.iter().map(|i| clips[*i].1).sum::<u64>();
    let speech: u64 = length(&shaping);
    let needed = ((speech as f32 * MIN_SHARE) as u64).clamp(MIN_TOTAL_MS.0, MIN_TOTAL_MS.1);
    groups.sort_by_key(|g| std::cmp::Reverse(length(g)));
    let mut kept: Vec<Vec<usize>> = groups
        .iter()
        .filter(|g| length(g) >= needed && (speech < SEVERAL_CLIPS_FROM_MS || g.len() > 1))
        .take(MAX_SPEAKERS)
        .cloned()
        .collect();
    if kept.is_empty() {
        kept.extend(groups.into_iter().next());
    }
    let mut centres: Vec<Vec<f32>> = kept.iter().map(|g| average(g)).collect();
    let closest = |centres: &[Vec<f32>], e: &[f32]| -> (usize, f32) {
        centres
            .iter()
            .enumerate()
            .map(|(i, c)| (i, cosine(c, e)))
            .fold((0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a })
    };
    // The averages follow the clips that clearly belong to them.
    for _ in 0..2 {
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); centres.len()];
        for i in &shaping {
            let (g, s) = closest(&centres, &unit[*i]);
            if s >= THRESHOLD {
                members[g].push(*i);
            }
        }
        for (centre, members) in centres.iter_mut().zip(&members) {
            if !members.is_empty() {
                *centre = average(members);
            }
        }
    }
    let of: Vec<usize> = unit.iter().map(|e| closest(&centres, e).0).collect();
    // Numbered by first appearance.
    let mut numbers: Vec<Option<usize>> = vec![None; centres.len()];
    let mut next = 0;
    of.into_iter()
        .map(|g| {
            *numbers[g].get_or_insert_with(|| {
                next += 1;
                next - 1
            })
        })
        .collect()
}

/// Average-linkage grouping of the clips `of` (unit vectors).
fn link(unit: &[Vec<f32>], of: &[usize]) -> Vec<Vec<usize>> {
    let n = of.len();
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    let mut sim = vec![f32::MIN; n * n];
    for i in 0..n {
        for j in 0..i {
            let s = dot(&unit[of[i]], &unit[of[j]]);
            sim[i * n + j] = s;
            sim[j * n + i] = s;
        }
    }
    let mut groups: Vec<Vec<usize>> = of.iter().map(|i| vec![*i]).collect();
    let mut alive = vec![true; n];
    // Closest other group of each group.
    let nearest = |sim: &[f32], alive: &[bool], i: usize| -> (f32, usize) {
        (0..n)
            .filter(|j| *j != i && alive[*j])
            .map(|j| (sim[i * n + j], j))
            .fold((f32::MIN, i), |a, b| if b.0 > a.0 { b } else { a })
    };
    let mut best: Vec<(f32, usize)> = (0..n).map(|i| nearest(&sim, &alive, i)).collect();
    while let Some(i) = (0..n)
        .filter(|i| alive[*i])
        .max_by(|a, b| best[*a].0.total_cmp(&best[*b].0))
    {
        let (s, j) = best[i];
        if s < LINK || i == j {
            break;
        }
        let (a, b) = (groups[i].len() as f32, groups[j].len() as f32);
        let moved = std::mem::take(&mut groups[j]);
        groups[i].extend(moved);
        alive[j] = false;
        for k in (0..n).filter(|k| *k != i && alive[*k]) {
            let s = (sim[i * n + k] * a + sim[j * n + k] * b) / (a + b);
            sim[i * n + k] = s;
            sim[k * n + i] = s;
        }
        best[i] = nearest(&sim, &alive, i);
        for k in 0..n {
            if alive[k] && k != i && (best[k].1 == i || best[k].1 == j) {
                best[k] = nearest(&sim, &alive, k);
            } else if alive[k] && k != i && sim[k * n + i] > best[k].0 {
                best[k] = (sim[k * n + i], i);
            }
        }
    }
    groups.retain(|g| !g.is_empty());
    groups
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
        assert_eq!(c.assign(&b, 3000), Some(0));
        assert_eq!(c.assign(&b, 5000), Some(1));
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

    /// Clip of voice `v`, slightly different each time.
    fn clip(v: usize, k: usize) -> Vec<f32> {
        let mut e = vec![0.0; 16];
        e[v] = 1.0;
        e[8 + (v * 3 + k) % 8] = 0.6;
        unit(&e)
    }

    fn grouped(clips: &[(Vec<f32>, u64)]) -> Vec<usize> {
        let refs: Vec<(&[f32], u64)> = clips.iter().map(|(e, d)| (e.as_slice(), *d)).collect();
        group(&refs)
    }

    #[test]
    fn a_short_clip_fills_the_window_by_repeating() {
        let w = fill_window(&[1.0, 2.0, 3.0]);
        assert_eq!(w.len(), WINDOW_SAMPLES);
        assert_eq!(&w[..5], &[1.0, 2.0, 3.0, 1.0, 2.0]);
        assert!(fill_window(&[]).iter().all(|x| *x == 0.0));
    }

    #[test]
    fn voices_are_grouped_whatever_their_order() {
        let order = [2, 0, 0, 1, 2, 0, 1, 1, 2, 0];
        let clips: Vec<(Vec<f32>, u64)> = order
            .iter()
            .enumerate()
            .map(|(k, v)| (clip(*v, k), 6_000))
            .collect();
        // Numbered by first appearance.
        assert_eq!(grouped(&clips), vec![0, 1, 1, 2, 0, 1, 2, 2, 0, 1]);
        assert!(grouped(&[]).is_empty());
        assert_eq!(grouped(&[(clip(0, 0), 900)]), vec![0]);
    }

    #[test]
    fn noises_do_not_become_people_in_a_long_meeting() {
        // Ten minutes of one voice, one cough and one short remark.
        let mut clips: Vec<(Vec<f32>, u64)> = (0..60).map(|k| (clip(0, k), 10_000)).collect();
        clips.insert(20, (clip(5, 1), 3_000));
        clips.push((clip(6, 2), 1_000));
        assert!(grouped(&clips).iter().all(|g| *g == 0));
        // Somebody who really takes part is a person.
        clips.extend((0..4).map(|k| (clip(3, k), 5_000)));
        let of = grouped(&clips);
        assert!(of[of.len() - 4..].iter().all(|g| *g == 1));
        assert!(of.iter().all(|g| *g < 2));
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
