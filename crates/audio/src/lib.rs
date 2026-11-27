//! cv-audio — pure audio logic: resampling, level detection, segmentation.
#![forbid(unsafe_code)]

pub mod capture;
pub mod level;
pub mod resample;
pub mod segment;

/// Sample rate expected by the speech engines.
pub const TARGET_RATE: u32 = 16_000;
