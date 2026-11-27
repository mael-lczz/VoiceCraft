//! Signal level and silence detection.

use cv_domain::InputSensitivity;

/// Root-mean-square level of a block (0.0 for an empty block).
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// RMS threshold for an input sensitivity preset. 0.0 means "never silent".
pub fn threshold_for(sensitivity: InputSensitivity) -> f32 {
    match sensitivity {
        InputSensitivity::Normal => 0.002,
        InputSensitivity::Low => 0.0005,
        InputSensitivity::Off => 0.0,
    }
}

/// Decides whether a block is silent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SilenceDetector {
    threshold: f32,
}

impl SilenceDetector {
    pub fn new(threshold: f32) -> Self {
        Self { threshold }
    }

    pub fn from_sensitivity(sensitivity: InputSensitivity) -> Self {
        Self::new(threshold_for(sensitivity))
    }

    pub fn threshold(&self) -> f32 {
        self.threshold
    }

    /// True when the block level is below the threshold. Never true when the threshold is 0.
    pub fn is_silent(&self, block: &[f32]) -> bool {
        self.threshold > 0.0 && rms(block) < self.threshold
    }
}

/// Window used by [`is_speech`] (20 ms at 16 kHz).
const FRAME: usize = 320;

/// True when at least one 20 ms frame of the clip is above `threshold`.
/// With a threshold of 0.0 any non-empty clip counts as speech.
pub fn is_speech_with(samples: &[f32], threshold: f32) -> bool {
    if samples.is_empty() {
        return false;
    }
    let det = SilenceDetector::new(threshold);
    samples.chunks(FRAME).any(|f| !det.is_silent(f))
}

/// Whole-clip check with the default (Normal) threshold; used to skip empty dictations.
pub fn is_speech(samples: &[f32]) -> bool {
    is_speech_with(samples, threshold_for(InputSensitivity::Normal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rms_of_constant_and_empty() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[0.5; 100]) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn presets() {
        assert_eq!(threshold_for(InputSensitivity::Normal), 0.002);
        assert_eq!(threshold_for(InputSensitivity::Low), 0.0005);
        assert_eq!(threshold_for(InputSensitivity::Off), 0.0);
    }

    #[test]
    fn off_is_never_silent() {
        let d = SilenceDetector::from_sensitivity(InputSensitivity::Off);
        assert!(!d.is_silent(&[0.0; 320]));
    }

    #[test]
    fn detects_silence_and_signal() {
        let d = SilenceDetector::from_sensitivity(InputSensitivity::Normal);
        assert!(d.is_silent(&[0.0001; 320]));
        assert!(!d.is_silent(&[0.05; 320]));
        let low = SilenceDetector::from_sensitivity(InputSensitivity::Low);
        assert!(!low.is_silent(&[0.001; 320]));
        assert!(d.is_silent(&[0.001; 320]));
    }

    #[test]
    fn clip_speech_detection() {
        assert!(!is_speech(&[]));
        assert!(!is_speech(&vec![0.0; 16_000]));
        let mut clip = vec![0.0; 16_000];
        clip[8_000..8_640].fill(0.1);
        assert!(is_speech(&clip));
        assert!(is_speech_with(&[0.0; 10], 0.0));
    }
}
