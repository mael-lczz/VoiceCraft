//! Development check of the real download path:
//! `cargo run -p cv-models --example fetch -- <models-root>`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn main() {
    let root = std::env::args().nth(1).expect("models root");
    let store = cv_models::ModelStore::new(root.into());
    let dl =
        cv_models::Downloader::with_default_space(store, Arc::new(cv_models::UreqSource::new()));
    let spec = cv_models::ModelSpec::parakeet_ultra();
    let mut last = 0;
    let r = dl.download(spec, &AtomicBool::new(false), &mut |p| {
        if p.downloaded / 1_000_000 != last {
            last = p.downloaded / 1_000_000;
            println!(
                "{} / {} MB  {}",
                p.downloaded / 1_000_000,
                p.total / 1_000_000,
                p.current_file
            );
        }
    });
    println!("result: {r:?}");
}
