//! Development benchmark: `cargo run --release -p cv-transcription --example bench -- <model-dir> <16k-mono.wav>`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("model dir"));
    let wav = args.next().expect("wav");
    let mut reader = hound::WavReader::open(&wav).expect("wav");
    let spec = reader.spec();
    assert_eq!(
        (spec.sample_rate, spec.channels),
        (16_000, 1),
        "need 16 kHz mono"
    );
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.unwrap() as f32 / 32768.0)
        .collect();
    let t0 = Instant::now();
    let mut p = cv_transcription::parakeet::Parakeet::load(&dir).expect("load");
    println!("load: {:?}", t0.elapsed());
    p.transcribe_window(&vec![0.0; 16_000], 0).expect("warmup");
    let audio_s = samples.len() as f64 / 16_000.0;
    let t1 = Instant::now();
    let words = cv_transcription::long::transcribe_long(&mut p, &samples).expect("transcribe");
    let el = t1.elapsed().as_secs_f64();
    println!(
        "audio {audio_s:.1}s, transcribe {el:.3}s, speed {:.0}x real time",
        audio_s / el
    );
    println!("{}", cv_transcription::tokenizer::join_words(&words));
}
