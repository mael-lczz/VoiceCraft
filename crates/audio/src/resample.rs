//! Conversion to 16 kHz mono f32, in streaming fashion.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler as _};

use crate::TARGET_RATE;

/// Errors from the resampler.
#[derive(Debug, thiserror::Error)]
pub enum ResampleError {
    #[error("invalid sample rate: {0}")]
    InvalidRate(u32),
    #[error("resampler setup failed: {0}")]
    Setup(String),
    #[error("resampling failed: {0}")]
    Process(String),
}

/// Averages interleaved channels into one mono channel.
pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    let inv = 1.0 / channels as f32;
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() * inv)
        .collect()
}

const CHUNK: usize = 1024;

/// Streaming mono resampler from any rate to 16 kHz.
pub struct Resampler {
    /// `None` when the input is already 16 kHz (exact passthrough).
    inner: Option<Box<Fft<f32>>>,
    in_rate: u32,
    pending: Vec<f32>,
    in_total: u64,
    out_total: u64,
    skip: usize,
}

impl std::fmt::Debug for Resampler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resampler")
            .field("in_rate", &self.in_rate)
            .finish_non_exhaustive()
    }
}

impl Resampler {
    pub fn new(in_rate: u32) -> Result<Self, ResampleError> {
        if in_rate == 0 {
            return Err(ResampleError::InvalidRate(in_rate));
        }
        let (inner, skip) = if in_rate == TARGET_RATE {
            (None, 0)
        } else {
            let r = Fft::<f32>::new(
                in_rate as usize,
                TARGET_RATE as usize,
                CHUNK,
                1,
                FixedSync::Input,
            )
            .map_err(|e| ResampleError::Setup(e.to_string()))?;
            let skip = r.output_delay();
            (Some(Box::new(r)), skip)
        };
        Ok(Self {
            inner,
            in_rate,
            pending: Vec::new(),
            in_total: 0,
            out_total: 0,
            skip,
        })
    }

    /// Feeds mono samples at the input rate; returns the 16 kHz samples ready so far.
    pub fn push(&mut self, input: &[f32]) -> Result<Vec<f32>, ResampleError> {
        if self.inner.is_none() {
            return Ok(input.to_vec());
        }
        self.in_total += input.len() as u64;
        self.pending.extend_from_slice(input);
        let mut out = Vec::new();
        while let Some(r) = self.inner.as_mut() {
            let need = r.input_frames_next();
            if self.pending.len() < need {
                break;
            }
            let adapter = InterleavedSlice::new(&self.pending[..need], 1, need)
                .map_err(|e| ResampleError::Process(e.to_string()))?;
            let res = r
                .process(&adapter, None)
                .map_err(|e| ResampleError::Process(e.to_string()))?;
            self.pending.drain(..need);
            self.absorb(res.take_data(), &mut out);
        }
        Ok(out)
    }

    /// Drains the remaining samples (call once at the end of the stream).
    pub fn flush(&mut self) -> Result<Vec<f32>, ResampleError> {
        let mut out = Vec::new();
        if self.inner.is_none() {
            return Ok(out);
        }
        let expected = (self.in_total * u64::from(TARGET_RATE)).div_ceil(u64::from(self.in_rate));
        // Feed the tail (then silence) until the whole signal has come out.
        let mut guard = 0;
        while self.out_total < expected && guard < 64 {
            guard += 1;
            let Some(r) = self.inner.as_mut() else { break };
            let need = r.input_frames_next();
            let have = self.pending.len().min(need);
            let mut buf = vec![0.0f32; need];
            buf[..have].copy_from_slice(&self.pending[..have]);
            self.pending.drain(..have);
            let adapter = InterleavedSlice::new(&buf[..], 1, need)
                .map_err(|e| ResampleError::Process(e.to_string()))?;
            let indexing = Indexing {
                input_offset: 0,
                output_offset: 0,
                partial_len: Some(have),
                active_channels_mask: None,
            };
            let res = r
                .process(&adapter, Some(&indexing))
                .map_err(|e| ResampleError::Process(e.to_string()))?;
            self.absorb(res.take_data(), &mut out);
        }
        let over = self.out_total.saturating_sub(expected) as usize;
        out.truncate(out.len().saturating_sub(over));
        self.out_total = expected.min(self.out_total);
        self.pending.clear();
        Ok(out)
    }

    fn absorb(&mut self, mut data: Vec<f32>, out: &mut Vec<f32>) {
        let skip = self.skip.min(data.len());
        self.skip -= skip;
        data.drain(..skip);
        self.out_total += data.len() as u64;
        out.extend(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize)
            .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin() * 0.5)
            .collect()
    }

    fn crossings(x: &[f32]) -> usize {
        x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
    }

    #[test]
    fn mono_averages_channels() {
        assert_eq!(to_mono(&[1.0, 3.0, 2.0, 4.0], 2), vec![2.0, 3.0]);
        assert_eq!(to_mono(&[1.0, 2.0], 1), vec![1.0, 2.0]);
    }

    #[test]
    fn downsample_48k_length_and_frequency() {
        let input = sine(48_000, 440.0, 2.0);
        let mut r = Resampler::new(48_000).unwrap();
        let mut out = Vec::new();
        for chunk in input.chunks(1000) {
            out.extend(r.push(chunk).unwrap());
        }
        out.extend(r.flush().unwrap());
        assert_eq!(out.len(), 32_000);
        let c = crossings(&out);
        assert!((875..=885).contains(&c), "crossings {c}");
        assert!(out.iter().any(|s| s.abs() > 0.4));
    }

    #[test]
    fn passthrough_16k_is_exact() {
        let input = sine(16_000, 300.0, 0.5);
        let mut r = Resampler::new(16_000).unwrap();
        let mut out = r.push(&input).unwrap();
        out.extend(r.flush().unwrap());
        assert_eq!(out, input);
    }

    #[test]
    fn zero_rate_rejected() {
        assert!(Resampler::new(0).is_err());
    }
}
