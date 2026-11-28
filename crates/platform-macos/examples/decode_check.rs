//! Diagnostic: decodes a media file to 16 kHz mono and prints sample count, duration and RMS.
//! `cargo run -p cv-platform-macos --example decode_check -- /path/to/file`
#![allow(clippy::print_stdout)]

use std::sync::atomic::AtomicBool;

use cv_platform_macos::media_file::{decode_to_16k_mono, duration_secs};

fn main() {
    let Some(arg) = std::env::args().nth(1) else {
        println!("usage: decode_check <file>");
        return;
    };
    let path = std::path::Path::new(&arg);
    println!("duration: {:?}", duration_secs(path));
    let cancel = AtomicBool::new(false);
    let mut last = 0.0_f32;
    let mut progress = |p: f32| last = p;
    match decode_to_16k_mono(path, &mut progress, &cancel) {
        Ok(samples) => {
            let rms =
                (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
            println!(
                "{} samples = {:.3} s, rms {rms:.5}, last progress {last:.2}",
                samples.len(),
                samples.len() as f64 / 16_000.0
            );
        }
        Err(e) => println!("error: {e}"),
    }
}
