//! Diagnostic: starts the system audio tap for a few seconds and prints the level it receives.
//! `cargo run -p cv-platform-macos --example tap_check` (play some sound meanwhile).
//! All zeros while sound plays means the System Audio Recording permission is missing.
#![allow(clippy::print_stdout)]

fn main() {
    let mut tap = match cv_platform_macos::system_audio::SystemAudioTap::start() {
        Ok(t) => t,
        Err(e) => {
            println!("tap failed: {e}");
            return;
        }
    };
    println!(
        "tap started: {} Hz, {} ch",
        tap.sample_rate(),
        tap.channels()
    );
    let mut buf = Vec::new();
    for second in 0..6 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        buf.clear();
        tap.drain_into(&mut buf);
        let peak = buf.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        let rms = (buf.iter().map(|s| s * s).sum::<f32>() / buf.len().max(1) as f32).sqrt();
        println!(
            "second {second}: {} samples, rms {rms:.5}, peak {peak:.4}",
            buf.len()
        );
    }
}
