//! Cutting long 16 kHz audio into windows at the quietest points.

use crate::level::{SilenceDetector, rms};

/// Frame size used to look for quiet points: 20 ms at 16 kHz.
pub const FRAME: usize = 320;

/// A range of samples, `start..end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }
}

/// Index of the quietest frame start in `lo..hi` (frames fully inside), if any.
fn quietest_frame(samples: &[f32], lo: usize, hi: usize) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    let mut pos = lo;
    while pos + FRAME <= hi {
        let level = rms(&samples[pos..pos + FRAME]);
        // `<=` prefers the latest of equally quiet frames, which keeps windows long.
        if best.is_none_or(|(_, b)| level <= b) {
            best = Some((pos, level));
        }
        pos += FRAME;
    }
    best.map(|(p, _)| p)
}

/// Plans windows of at most `max_len` samples. When more audio remains, the cut is placed at the
/// quietest 20 ms frame within the last `search` samples of the window and the next window starts
/// `overlap` samples before the cut. Window starts strictly increase.
pub fn plan_segments(samples: &[f32], max_len: usize, overlap: usize, search: usize) -> Vec<Span> {
    let n = samples.len();
    let mut spans = Vec::new();
    if n == 0 || max_len == 0 {
        return spans;
    }
    let mut start = 0;
    loop {
        if n - start <= max_len {
            spans.push(Span { start, end: n });
            break;
        }
        let window_end = start + max_len;
        // The cut must leave room for progress: start + overlap < cut.
        let lo = window_end
            .saturating_sub(search)
            .max(start + overlap + FRAME / 2);
        let cut = quietest_frame(samples, lo.min(window_end), window_end)
            .map_or(window_end, |p| p + FRAME / 2)
            .min(window_end);
        spans.push(Span { start, end: cut });
        let next = cut.saturating_sub(overlap).max(start + 1);
        start = next;
    }
    spans
}

/// A segment emitted by [`LiveSegmenter`].
#[derive(Debug, Clone, PartialEq)]
pub struct LiveSegment {
    /// Offset of the first sample in the stream, in samples.
    pub start_sample: u64,
    pub samples: Vec<f32>,
}

/// Streaming segmenter for live meetings (16 kHz).
#[derive(Debug)]
pub struct LiveSegmenter {
    min_len: usize,
    max_len: usize,
    pause_len: usize,
    detector: SilenceDetector,
    buf: Vec<f32>,
    buf_start: u64,
    scan: usize,
    silent_run: usize,
    has_speech: bool,
}

/// Search window for forced cuts: the last 3 s.
const FORCED_SEARCH: usize = 48_000;

impl LiveSegmenter {
    pub fn new(min_len: usize, max_len: usize, pause_ms: u32, threshold: f32) -> Self {
        Self {
            min_len,
            max_len: max_len.max(FRAME),
            pause_len: pause_ms as usize * 16,
            detector: SilenceDetector::new(threshold),
            buf: Vec::new(),
            buf_start: 0,
            scan: 0,
            silent_run: 0,
            has_speech: false,
        }
    }

    pub fn push(&mut self, samples: &[f32]) -> Vec<LiveSegment> {
        self.buf.extend_from_slice(samples);
        let mut out = Vec::new();
        while self.scan + FRAME <= self.buf.len() {
            let end = self.scan + FRAME;
            if self.detector.is_silent(&self.buf[self.scan..end]) {
                self.silent_run += FRAME;
            } else {
                self.silent_run = 0;
                self.has_speech = true;
            }
            self.scan = end;

            if self.silent_run >= self.pause_len {
                if !self.has_speech {
                    // Only silence so far: drop it.
                    self.take(end, false);
                    continue;
                }
                if end >= self.min_len {
                    if let Some(seg) = self.take(end, true) {
                        out.push(seg);
                    }
                    continue;
                }
            }
            if end >= self.max_len {
                let lo = self.max_len.saturating_sub(FORCED_SEARCH);
                let cut = quietest_frame(&self.buf, lo, self.max_len)
                    .map_or(self.max_len, |p| p + FRAME / 2);
                if let Some(seg) = self.take(cut, self.has_speech) {
                    out.push(seg);
                }
            }
        }
        out
    }

    /// Discards the buffered audio and continues the stream at `sample` (used when a source
    /// restarts mid-meeting, so its timestamps stay aligned with the meeting clock).
    pub fn restart_at(&mut self, sample: u64) {
        self.buf.clear();
        self.buf_start = sample.max(self.buf_start);
        self.scan = 0;
        self.silent_run = 0;
        self.has_speech = false;
    }

    /// Emits what is left at the end of the stream, if it contains speech.
    pub fn finish(&mut self) -> Option<LiveSegment> {
        let len = self.buf.len();
        self.take(len, self.has_speech)
    }

    /// Removes the first `len` samples; returns them as a segment when `emit`.
    fn take(&mut self, len: usize, emit: bool) -> Option<LiveSegment> {
        let len = len.min(self.buf.len());
        let samples: Vec<f32> = self.buf.drain(..len).collect();
        let seg = (emit && !samples.is_empty()).then_some(LiveSegment {
            start_sample: self.buf_start,
            samples,
        });
        self.buf_start += len as u64;
        // Rescan the remainder from its start.
        self.scan = 0;
        self.silent_run = 0;
        self.has_speech = false;
        seg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise burst of `len` samples.
    fn burst(len: usize, seed: &mut u32) -> Vec<f32> {
        (0..len)
            .map(|_| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((*seed >> 16) as f32 / 32_768.0 - 1.0) * 0.3
            })
            .collect()
    }

    fn silence(len: usize) -> Vec<f32> {
        vec![0.0; len]
    }

    /// Noise with a silence of `gap` samples starting at `at`.
    fn with_gap(total: usize, at: usize, gap: usize) -> Vec<f32> {
        let mut seed = 7;
        let mut v = burst(total, &mut seed);
        v[at..at + gap].fill(0.0);
        v
    }

    #[test]
    fn short_audio_is_one_span() {
        let v = vec![0.1; 1000];
        assert_eq!(
            plan_segments(&v, 240_000, 16_000, 48_000),
            vec![Span {
                start: 0,
                end: 1000
            }]
        );
        assert!(plan_segments(&[], 240_000, 16_000, 48_000).is_empty());
    }

    #[test]
    fn cut_lands_in_silence_and_overlap_is_correct() {
        // 40 s of noise with a 0.5 s silence at 13.0 s (inside the last 3 s of the first window).
        let v = with_gap(640_000, 208_000, 8_000);
        let spans = plan_segments(&v, 240_000, 16_000, 48_000);
        assert!(spans.len() >= 3);
        let first = spans[0];
        assert!(first.end > 208_000 && first.end < 216_000, "{first:?}");
        assert_eq!(spans[1].start, first.end - 16_000);
        for s in &spans {
            assert!(s.len() <= 240_000);
        }
    }

    #[test]
    fn spans_cover_audio_and_progress() {
        let mut seed = 3;
        let v = burst(1_000_000, &mut seed);
        let spans = plan_segments(&v, 240_000, 16_000, 48_000);
        assert_eq!(spans[0].start, 0);
        assert_eq!(spans.last().map(|s| s.end), Some(v.len()));
        for w in spans.windows(2) {
            assert!(w[1].start > w[0].start);
            assert!(w[1].start <= w[0].end, "gap between spans");
            assert_eq!(w[0].end - w[1].start, 16_000);
        }
        assert!(spans.iter().all(|s| s.len() <= 240_000));
    }

    #[test]
    fn degenerate_parameters_still_progress() {
        let mut seed = 5;
        let v = burst(5_000, &mut seed);
        let spans = plan_segments(&v, 1_000, 2_000, 500);
        for w in spans.windows(2) {
            assert!(w[1].start > w[0].start);
        }
        assert_eq!(spans.last().map(|s| s.end), Some(5_000));
    }

    #[test]
    fn live_emits_at_pause() {
        let mut seed = 11;
        let mut stream = burst(4 * 16_000, &mut seed);
        stream.extend(silence(10_000)); // > 600 ms
        stream.extend(burst(16_000, &mut seed));
        let mut seg = LiveSegmenter::new(48_000, 240_000, 600, 0.002);
        let mut out = Vec::new();
        for chunk in stream.chunks(1_600) {
            out.extend(seg.push(chunk));
        }
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].start_sample, 0);
        assert!(out[0].samples.len() >= 64_000 + 9_600);
        let tail = seg.finish().expect("tail");
        assert_eq!(tail.start_sample, out[0].samples.len() as u64);
        assert!(seg.finish().is_none());
    }

    #[test]
    fn live_respects_min_len() {
        let mut seed = 13;
        let mut stream = burst(16_000, &mut seed); // 1 s speech
        stream.extend(silence(16_000)); // pause too early to cut
        stream.extend(burst(3 * 16_000, &mut seed));
        stream.extend(silence(16_000));
        let mut seg = LiveSegmenter::new(48_000, 240_000, 600, 0.002);
        let out = seg.push(&stream);
        assert_eq!(out.len(), 1);
        assert!(out[0].samples.len() >= 48_000);
    }

    #[test]
    fn live_forces_cut_at_max_len() {
        let mut seed = 17;
        // 25 s of continuous noise with one short (200 ms) dip at 13 s.
        let mut stream = burst(400_000, &mut seed);
        stream[208_000..211_200].fill(0.0);
        let mut seg = LiveSegmenter::new(48_000, 240_000, 600, 0.002);
        let mut out = Vec::new();
        for chunk in stream.chunks(4_000) {
            out.extend(seg.push(chunk));
        }
        assert_eq!(out.len(), 1);
        let s = &out[0];
        assert!(s.samples.len() <= 240_000);
        assert!(
            s.samples.len() > 208_000 && s.samples.len() < 211_200,
            "{}",
            s.samples.len()
        );
        let tail = seg.finish().expect("tail");
        assert_eq!(tail.start_sample, s.samples.len() as u64);
        assert_eq!(tail.samples.len(), 400_000 - s.samples.len());
    }

    #[test]
    fn live_drops_leading_silence() {
        let mut seg = LiveSegmenter::new(48_000, 240_000, 600, 0.002);
        assert!(seg.push(&silence(100_000)).is_empty());
        assert!(seg.finish().is_none());
    }

    #[test]
    fn restart_keeps_timestamps_on_the_stream_clock() {
        let mut seg = LiveSegmenter::new(16_000, 160_000, 300, 0.01);
        seg.push(&silence(8_000));
        seg.restart_at(32_000);
        let mut seed = 3;
        let mut out = seg.push(&burst(20_000, &mut seed));
        out.extend(seg.push(&silence(8_000)));
        assert_eq!(out.first().map(|s| s.start_sample), Some(32_000));
    }
}
