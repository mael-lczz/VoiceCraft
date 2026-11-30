//! Development tool: groups the voices of a `speaker_dump` file and prints each clip's group.
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
fn main() {
    let text = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let clips: Vec<(Vec<f32>, u64)> = text
        .lines()
        .map(|l| {
            let v: Vec<f64> = l.split(' ').map(|x| x.parse().unwrap()).collect();
            let e = v[3..].iter().map(|x| *x as f32).collect();
            (e, (v[1] - v[0]) as u64)
        })
        .collect();
    let refs: Vec<(&[f32], u64)> = clips.iter().map(|(e, d)| (e.as_slice(), *d)).collect();
    let t = std::time::Instant::now();
    let of = cv_transcription::speakers::group(&refs);
    eprintln!("{:?}", t.elapsed());
    for n in 0..10 {
        let ms: u64 = of
            .iter()
            .zip(&clips)
            .filter(|(g, _)| **g == n)
            .map(|(_, c)| c.1)
            .sum();
        let count = of.iter().filter(|g| **g == n).count();
        if count > 0 {
            println!("group {n}: {count} clips, {} s", ms / 1000);
        }
    }
}
