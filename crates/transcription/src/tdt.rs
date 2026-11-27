//! Greedy decoding for a Token-and-Duration Transducer (TDT).
//!
//! For every encoder frame the joint network predicts a token (or blank) and how many
//! frames to skip. Non-blank tokens update the prediction network state.

/// Blank token id (one past the last vocabulary id).
pub const BLANK: u32 = 8192;
/// Frames skipped for each duration index predicted by the joint network.
pub const DURATIONS: [usize; 5] = [0, 1, 2, 3, 4];
/// Safety cap on tokens emitted without advancing a frame.
pub const MAX_SYMBOLS_PER_FRAME: usize = 10;

/// The two networks used by the decoder. Implemented by the Core ML engine and by test fakes.
pub trait TdtNetworks {
    type Error;
    /// Prediction network state (opaque to the decoder).
    type State: Clone;

    /// Initial (zero) state.
    fn initial_state(&self) -> Self::State;
    /// Runs the prediction network on `token`; returns its output vector and the new state.
    fn predict(
        &mut self,
        token: u32,
        state: &Self::State,
    ) -> Result<(Vec<f32>, Self::State), Self::Error>;
    /// Runs the joint network on one encoder frame; returns (token id, duration index).
    fn joint(
        &mut self,
        encoder_frame: &[f32],
        prediction: &[f32],
    ) -> Result<(u32, usize), Self::Error>;
}

/// A decoded token and the encoder frame it was emitted at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameToken {
    pub token: u32,
    pub frame: usize,
}

/// Decodes `frames` (each of the encoder's hidden size) greedily.
pub fn greedy_decode<N: TdtNetworks>(
    net: &mut N,
    frames: &[&[f32]],
) -> Result<Vec<FrameToken>, N::Error> {
    let mut out = Vec::new();
    let mut state = net.initial_state();
    let (mut pred, mut next_state) = net.predict(BLANK, &state)?;
    let mut t = 0usize;
    let mut symbols = 0usize;
    while t < frames.len() {
        let (token, dur_idx) = net.joint(frames[t], &pred)?;
        let mut skip = DURATIONS.get(dur_idx).copied().unwrap_or(1);
        if token != BLANK {
            out.push(FrameToken { token, frame: t });
            state = next_state;
            (pred, next_state) = net.predict(token, &state)?;
            symbols += 1;
        }
        if skip == 0 && (token == BLANK || symbols >= MAX_SYMBOLS_PER_FRAME) {
            skip = 1;
        }
        if skip > 0 {
            symbols = 0;
        }
        t += skip;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scripted fake: `script[t]` lists (token, duration index) answers for frame `t`,
    /// consumed in order; the prediction output is the last emitted token.
    struct Fake {
        script: Vec<Vec<(u32, usize)>>,
        cursor: Vec<usize>,
        predicted: Vec<u32>,
    }

    impl Fake {
        fn new(script: Vec<Vec<(u32, usize)>>) -> Self {
            let n = script.len();
            Self {
                script,
                cursor: vec![0; n],
                predicted: Vec::new(),
            }
        }
    }

    impl TdtNetworks for Fake {
        type Error = ();
        type State = u32;
        fn initial_state(&self) -> u32 {
            0
        }
        fn predict(&mut self, token: u32, state: &u32) -> Result<(Vec<f32>, u32), ()> {
            self.predicted.push(token);
            Ok((vec![token as f32], state + 1))
        }
        fn joint(&mut self, frame: &[f32], _pred: &[f32]) -> Result<(u32, usize), ()> {
            let t = frame[0] as usize;
            let c = self.cursor[t];
            self.cursor[t] += 1;
            Ok(self.script[t].get(c).copied().unwrap_or((BLANK, 1)))
        }
    }

    fn frames(n: usize) -> Vec<Vec<f32>> {
        (0..n).map(|t| vec![t as f32]).collect()
    }

    fn run(script: Vec<Vec<(u32, usize)>>) -> (Vec<FrameToken>, Vec<u32>) {
        let f = frames(script.len());
        let refs: Vec<&[f32]> = f.iter().map(Vec::as_slice).collect();
        let mut fake = Fake::new(script);
        let out = greedy_decode(&mut fake, &refs).expect("decode");
        (out, fake.predicted)
    }

    #[test]
    fn blanks_only_gives_nothing() {
        let (out, pred) = run(vec![vec![(BLANK, 1)]; 4]);
        assert!(out.is_empty());
        assert_eq!(pred, vec![BLANK]);
    }

    #[test]
    fn durations_skip_frames() {
        // Frame 0 emits 5 and skips 2 frames; frame 2 emits 7 and skips to the end.
        let (out, _) = run(vec![
            vec![(5, 2)],
            vec![(99, 1)],
            vec![(7, 4)],
            vec![(99, 1)],
        ]);
        assert_eq!(
            out,
            vec![
                FrameToken { token: 5, frame: 0 },
                FrameToken { token: 7, frame: 2 }
            ]
        );
    }

    #[test]
    fn zero_duration_emits_several_tokens_on_one_frame() {
        let (out, pred) = run(vec![vec![(1, 0), (2, 0), (3, 1)], vec![(BLANK, 1)]]);
        let toks: Vec<u32> = out.iter().map(|t| t.token).collect();
        assert_eq!(toks, vec![1, 2, 3]);
        assert!(out.iter().all(|t| t.frame == 0));
        assert_eq!(pred, vec![BLANK, 1, 2, 3]);
    }

    #[test]
    fn blank_with_zero_duration_still_advances() {
        let (out, _) = run(vec![vec![(BLANK, 0)], vec![(4, 1)]]);
        assert_eq!(out, vec![FrameToken { token: 4, frame: 1 }]);
    }

    #[test]
    fn symbol_cap_prevents_infinite_loop() {
        let (out, _) = run(vec![vec![(1, 0); 50]]);
        assert_eq!(out.len(), MAX_SYMBOLS_PER_FRAME);
    }
}
