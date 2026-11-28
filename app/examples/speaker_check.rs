//! Measures speaker similarities with text-to-speech voices (development tool).
//! `cargo run --release -p voicecraft --example speaker_check`
//! Downloads the speaker model into the app's models folder when missing.
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cv_models::{Downloader, ModelSpec, ModelStatus, ModelStore, UreqSource};
use cv_transcription::speakers::{SpeakerEmbedder, cosine};

const FR: [&str; 2] = [
    "Bonjour à tous, merci d'être venus à cette réunion. Nous allons parler du budget de l'année prochaine.",
    "Je pense que nous devrions reporter la livraison de deux semaines, le temps de finir les tests.",
];
const EN: [&str; 2] = [
    "Hello everyone, thanks for joining the meeting. Today we are going to talk about next year's budget.",
    "I think we should postpone the delivery by two weeks, so we can finish all of the tests properly.",
];

fn synth(dir: &std::path::Path, voice: &str, text: &str, n: usize) -> Vec<f32> {
    let aiff = dir.join(format!("{voice}-{n}.aiff"));
    let wav = dir.join(format!("{voice}-{n}.wav"));
    assert!(
        Command::new("say")
            .args(["-v", voice, "-o"])
            .arg(&aiff)
            .arg(text)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("afconvert")
            .args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"])
            .arg(&aiff)
            .arg(&wav)
            .status()
            .unwrap()
            .success()
    );
    hound::WavReader::open(&wav)
        .unwrap()
        .samples::<i16>()
        .map(|s| f32::from(s.unwrap()) / 32768.0)
        .collect()
}

fn main() {
    let root = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .join("Library/Application Support/VoiceCraft/models");
    let store = ModelStore::new(root);
    let spec = ModelSpec::speaker_embedding();
    if store.status(spec) != ModelStatus::Installed {
        println!("downloading speaker model…");
        Downloader::with_default_space(store.clone(), Arc::new(UreqSource::new()))
            .download(spec, &AtomicBool::new(false), &mut |_| {})
            .expect("download");
    }
    let mut emb = SpeakerEmbedder::load(&store.dir(spec)).expect("load");
    let tmp = tempfile::tempdir().unwrap();
    let voices = [
        ("Thomas", FR),
        ("Amélie", FR),
        ("Daniel", EN),
        ("Samantha", EN),
    ];
    let mut e: Vec<(&str, Vec<Vec<f32>>)> = Vec::new();
    for (v, texts) in voices {
        let list = texts
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let s = synth(tmp.path(), v, t, i);
                let t0 = std::time::Instant::now();
                let r = emb.embed(&s).unwrap();
                println!(
                    "{v} #{i}: {:.1}s audio, dim {}, {:?}",
                    s.len() as f32 / 16000.0,
                    r.len(),
                    t0.elapsed()
                );
                r
            })
            .collect();
        e.push((v, list));
    }
    for (v, l) in &e {
        println!("same voice {v}: {:.3}", cosine(&l[0], &l[1]));
    }
    for i in 0..e.len() {
        for j in i + 1..e.len() {
            let sims: Vec<String> = (0..2)
                .flat_map(|a| (0..2).map(move |b| (a, b)))
                .map(|(a, b)| format!("{:.3}", cosine(&e[i].1[a], &e[j].1[b])))
                .collect();
            println!("{} vs {}: {}", e[i].0, e[j].0, sims.join(" "));
        }
    }
}
