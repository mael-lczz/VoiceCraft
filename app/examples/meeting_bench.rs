//! Development check of the meeting pipeline on a recording: cuts a 16 kHz mono WAV like a live
//! meeting (segmenter + speech filter), transcribes each part and prints the text, so cutting
//! settings can be compared.
//! `cargo run --release -p voicecraft --example meeting_bench -- <model-dir> <wav> <min_s> <max_s> <pause_ms>`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]

use cv_audio::level::{is_speech_with, threshold_for};
use cv_audio::segment::LiveSegmenter;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::PathBuf::from(&args[0]);
    let mut reader = hound::WavReader::open(&args[1]).expect("wav");
    assert_eq!(reader.spec().sample_rate, 16_000, "need 16 kHz mono");
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.unwrap() as f32 / 32768.0)
        .collect();
    let min_s: usize = args[2].parse().unwrap();
    let max_s: usize = args[3].parse().unwrap();
    let pause: u32 = args[4].parse().unwrap();
    let threshold = threshold_for(cv_domain::settings::InputSensitivity::Normal);
    let mut seg = LiveSegmenter::new(min_s * 16_000, max_s * 16_000, pause, threshold);
    let mut parts = Vec::new();
    for chunk in samples.chunks(800) {
        parts.extend(seg.push(chunk));
    }
    parts.extend(seg.finish());
    let mut p = cv_transcription::parakeet::Parakeet::load(&dir).expect("load");
    let mut texts = Vec::new();
    for part in parts {
        if !is_speech_with(&part.samples, threshold) {
            continue;
        }
        let words = cv_transcription::long::transcribe_long(&mut p, &part.samples).expect("tr");
        texts.push(cv_transcription::tokenizer::join_words(&words));
    }
    println!("{} parts", texts.len());
    println!("{}", texts.join(" | "));
}
