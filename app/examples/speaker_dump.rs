//! Development tool: cuts a kept recording like a meeting and writes the voice embedding of
//! each part (`start_ms end_ms rms v0 v1 …`, one line each), to study speaker grouping.
//! `cargo run --release -p voicecraft --example speaker_dump -- recording.m4a left out.txt`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use std::io::Write;
use std::sync::atomic::AtomicBool;

use cv_audio::level::{is_speech_with, rms};
use cv_audio::segment::LiveSegmenter;
use cv_models::{ModelSpec, ModelStore};
use cv_transcription::speakers::SpeakerEmbedder;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let left = args[2] == "left";
    let min: usize = args.get(4).map_or(3, |s| s.parse().unwrap());
    let max: usize = args.get(5).map_or(15, |s| s.parse().unwrap());
    let pause: u32 = args.get(6).map_or(600, |s| s.parse().unwrap());
    let root = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .join("Library/Application Support/VoiceCraft/models");
    let store = ModelStore::new(root);
    let mut emb = SpeakerEmbedder::load(&store.dir(ModelSpec::speaker_embedding())).expect("load");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap());
    let mut seg = LiveSegmenter::new(min * 16_000, max * 16_000, pause, 0.002);
    let mut mono = Vec::new();
    let mut all = Vec::new();
    cv_platform_macos::media_file::decode_16k_chunks(
        std::path::Path::new(&args[1]),
        2,
        &mut |chunk| {
            mono.clear();
            for [l, r] in chunk.as_chunks::<2>().0 {
                mono.push(if left { *l } else { *r });
            }
            all.extend(seg.push(&mono));
        },
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    all.extend(seg.finish());
    let t = std::time::Instant::now();
    let mut n = 0;
    for s in all {
        if !is_speech_with(&s.samples, 0.002) {
            continue;
        }
        let e = emb.embed(&s.samples).unwrap();
        let start = s.start_sample / 16;
        write!(
            out,
            "{} {} {}",
            start,
            start + s.samples.len() as u64 / 16,
            rms(&s.samples)
        )
        .unwrap();
        for v in e {
            write!(out, " {v}").unwrap();
        }
        writeln!(out).unwrap();
        n += 1;
    }
    println!("{n} parts, {:?}", t.elapsed());
}
