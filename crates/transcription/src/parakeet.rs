//! Parakeet Ultra on Core ML (Neural Engine): one 15 s window at a time.
//! Contract: docs/parakeet-model.md.

use std::path::Path;

use cv_platform_macos::coreml::{ComputeUnits, CoreMlError, MlModel, TensorIn};

use crate::tdt::{self, TdtNetworks};
use crate::tokenizer::{VocabError, Vocabulary, Word};

/// Sample rate expected by the model.
pub const SAMPLE_RATE: u32 = 16_000;
/// Samples in one window (15 s).
pub const WINDOW_SAMPLES: usize = 240_000;
/// Duration of one encoder frame.
pub const FRAME_MS: u64 = 80;
const ENC_DIM: usize = 1024;
const PRED_DIM: usize = 640;
const STATE_LEN: usize = 2 * PRED_DIM;
const STATE_SHAPE: [usize; 3] = [2, 1, PRED_DIM];

/// Errors from the Parakeet engine.
#[derive(Debug, thiserror::Error)]
pub enum ParakeetError {
    #[error(transparent)]
    CoreMl(#[from] CoreMlError),
    #[error(transparent)]
    Vocab(#[from] VocabError),
    #[error("cannot read vocabulary: {0}")]
    Io(#[from] std::io::Error),
    #[error("unexpected model output: {0}")]
    Shape(String),
}

/// The four Core ML models and the vocabulary.
#[derive(Debug)]
pub struct Parakeet {
    preprocessor: MlModel,
    encoder: MlModel,
    decoder: MlModel,
    joint: MlModel,
    vocab: Vocabulary,
}

/// Prediction network state: LSTM hidden and cell (2 layers × 640).
#[derive(Debug, Clone)]
pub struct LstmState {
    h: Vec<f32>,
    c: Vec<f32>,
}

impl Parakeet {
    /// Loads the model files from `dir` (the pinned revision folder).
    pub fn load(dir: &Path) -> Result<Self, ParakeetError> {
        let units = ComputeUnits::CpuAndNeuralEngine;
        Ok(Self {
            preprocessor: MlModel::load(&dir.join("Preprocessor.mlmodelc"), units)?,
            encoder: MlModel::load(&dir.join("Encoder.mlmodelc"), units)?,
            decoder: MlModel::load(&dir.join("Decoder.mlmodelc"), units)?,
            joint: MlModel::load(&dir.join("JointDecisionv3.mlmodelc"), units)?,
            vocab: Vocabulary::from_json(&std::fs::read_to_string(
                dir.join("parakeet_v3_vocab.json"),
            )?)?,
        })
    }

    /// Transcribes up to 15 s of 16 kHz mono audio. Word times are relative to the window
    /// start plus `offset_ms`.
    pub fn transcribe_window(
        &mut self,
        samples: &[f32],
        offset_ms: u64,
    ) -> Result<Vec<Word>, ParakeetError> {
        let n = samples.len().min(WINDOW_SAMPLES);
        let mut audio = vec![0f32; WINDOW_SAMPLES];
        audio[..n].copy_from_slice(&samples[..n]);
        let len = [i32::try_from(n).unwrap_or(i32::MAX)];

        let pre = self.preprocessor.predict(&[
            (
                "audio_signal",
                TensorIn::F32 {
                    shape: &[1, WINDOW_SAMPLES],
                    data: &audio,
                },
            ),
            (
                "audio_length",
                TensorIn::I32 {
                    shape: &[1],
                    data: &len,
                },
            ),
        ])?;
        let mel = pre.f32("mel")?;
        let mel_len = pre.i32("mel_length")?;

        let enc = self.encoder.predict(&[
            (
                "mel",
                TensorIn::F32 {
                    shape: &mel.shape,
                    data: &mel.data,
                },
            ),
            (
                "mel_length",
                TensorIn::I32 {
                    shape: &[1],
                    data: &mel_len.data,
                },
            ),
        ])?;
        let encoded = enc.f32("encoder")?;
        let enc_len = enc.i32("encoder_length")?;
        let [_, dim, frames_total] = encoded.shape[..] else {
            return Err(ParakeetError::Shape(format!("encoder {:?}", encoded.shape)));
        };
        if dim != ENC_DIM {
            return Err(ParakeetError::Shape(format!("encoder dim {dim}")));
        }
        let valid = enc_len
            .data
            .first()
            .map_or(frames_total, |&l| (l.max(0) as usize).min(frames_total));

        // [1, D, T] → T frames of D values.
        let mut frames = vec![0f32; valid * dim];
        for d in 0..dim {
            let row = &encoded.data[d * frames_total..d * frames_total + valid];
            for (t, v) in row.iter().enumerate() {
                frames[t * dim + d] = *v;
            }
        }
        let frame_refs: Vec<&[f32]> = frames.chunks_exact(dim).collect();

        let tokens = tdt::greedy_decode(self, &frame_refs)?;
        let ids: Vec<u32> = tokens.iter().map(|t| t.token).collect();
        let times: Vec<u64> = tokens
            .iter()
            .map(|t| offset_ms + t.frame as u64 * FRAME_MS)
            .collect();
        Ok(self.vocab.words(&ids, &times, FRAME_MS))
    }
}

impl TdtNetworks for Parakeet {
    type Error = ParakeetError;
    type State = LstmState;

    fn initial_state(&self) -> LstmState {
        LstmState {
            h: vec![0.0; STATE_LEN],
            c: vec![0.0; STATE_LEN],
        }
    }

    fn predict(
        &mut self,
        token: u32,
        state: &LstmState,
    ) -> Result<(Vec<f32>, LstmState), ParakeetError> {
        let tok = [i32::try_from(token).unwrap_or(0)];
        let out = self.decoder.predict(&[
            (
                "targets",
                TensorIn::I32 {
                    shape: &[1, 1],
                    data: &tok,
                },
            ),
            (
                "target_length",
                TensorIn::I32 {
                    shape: &[1],
                    data: &[1],
                },
            ),
            (
                "h_in",
                TensorIn::F32 {
                    shape: &STATE_SHAPE,
                    data: &state.h,
                },
            ),
            (
                "c_in",
                TensorIn::F32 {
                    shape: &STATE_SHAPE,
                    data: &state.c,
                },
            ),
        ])?;
        let dec = out.f32("decoder")?.data;
        if dec.len() != PRED_DIM {
            return Err(ParakeetError::Shape(format!("decoder len {}", dec.len())));
        }
        Ok((
            dec,
            LstmState {
                h: out.f32("h_out")?.data,
                c: out.f32("c_out")?.data,
            },
        ))
    }

    fn joint(&mut self, frame: &[f32], pred: &[f32]) -> Result<(u32, usize), ParakeetError> {
        let out = self.joint.predict(&[
            (
                "encoder_step",
                TensorIn::F32 {
                    shape: &[1, ENC_DIM, 1],
                    data: frame,
                },
            ),
            (
                "decoder_step",
                TensorIn::F32 {
                    shape: &[1, PRED_DIM, 1],
                    data: pred,
                },
            ),
        ])?;
        let token = out.i32("token_id")?.data.first().copied().unwrap_or(0);
        let dur = out.i32("duration")?.data.first().copied().unwrap_or(1);
        Ok((
            u32::try_from(token).unwrap_or(tdt::BLANK),
            usize::try_from(dur).unwrap_or(1),
        ))
    }
}
