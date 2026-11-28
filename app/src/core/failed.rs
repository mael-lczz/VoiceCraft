//! Audio of dictations that could not be transcribed, kept so they can be retried from the
//! History: 16 kHz mono WAV files, at most 7 days, 20 files and 1 GB (oldest removed first).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const RATE: u32 = 16_000;
pub const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
pub const MAX_FILES: usize = 20;
pub const MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// Saves `samples` as `<dir>/<started_ms>.wav`; returns the file path.
pub fn save(dir: &Path, started_ms: u64, samples: &[f32]) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{started_ms}.wav"));
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec)?;
    for s in samples {
        // Clamped, so the cast cannot overflow.
        let v = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        writer.write_sample(v)?;
    }
    writer.finalize()?;
    Ok(path)
}

/// Reads a file written by [`save`].
pub fn load(path: &Path) -> anyhow::Result<Vec<f32>> {
    let mut reader = hound::WavReader::open(path)?;
    let samples: Result<Vec<i16>, _> = reader.samples::<i16>().collect();
    Ok(samples?
        .into_iter()
        .map(|s| f32::from(s) / f32::from(i16::MAX))
        .collect())
}

/// Files to delete so the folder respects the limits: too old first, then the oldest beyond
/// [`MAX_FILES`] or [`MAX_BYTES`]. `files` are (path, modified, size).
pub fn to_prune(mut files: Vec<(PathBuf, SystemTime, u64)>, now: SystemTime) -> Vec<PathBuf> {
    files.sort_by_key(|(_, modified, _)| std::cmp::Reverse(*modified));
    let mut keep_bytes = 0_u64;
    let mut out = Vec::new();
    for (index, (path, modified, size)) in files.into_iter().enumerate() {
        let too_old = now.duration_since(modified).unwrap_or_default() > MAX_AGE;
        if too_old || index >= MAX_FILES || keep_bytes + size > MAX_BYTES {
            out.push(path);
        } else {
            keep_bytes += size;
        }
    }
    out
}

/// Applies the limits to the folder; returns the deleted files.
pub fn prune(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let files: Vec<(PathBuf, SystemTime, u64)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "wav"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((e.path(), meta.modified().ok()?, meta.len()))
        })
        .collect();
    let doomed = to_prune(files, SystemTime::now());
    for path in &doomed {
        let _ = std::fs::remove_file(path);
    }
    doomed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let samples: Vec<f32> = (0..1600).map(|i| (i as f32 / 100.0).sin() * 0.5).collect();
        let path = save(dir.path(), 42, &samples)?;
        let back = load(&path)?;
        assert_eq!(back.len(), samples.len());
        assert!((back[50] - samples[50]).abs() < 0.001);
        Ok(())
    }

    #[test]
    fn limits_remove_the_oldest() {
        let now = SystemTime::now();
        let day = Duration::from_secs(24 * 3600);
        let file = |name: &str, age: Duration, size: u64| (PathBuf::from(name), now - age, size);
        let mut files: Vec<_> = (0..22)
            .map(|i| file(&format!("{i}.wav"), Duration::from_secs(i * 60), 10))
            .collect();
        files.push(file("old.wav", 8 * day, 10));
        let doomed = to_prune(files, now);
        assert!(doomed.contains(&PathBuf::from("old.wav")));
        assert!(doomed.contains(&PathBuf::from("21.wav")));
        assert!(doomed.contains(&PathBuf::from("20.wav")));
        assert!(!doomed.contains(&PathBuf::from("0.wav")));
        assert_eq!(doomed.len(), 3);

        let big = vec![file("a.wav", day, MAX_BYTES), file("b.wav", 2 * day, 1)];
        assert_eq!(to_prune(big, now), vec![PathBuf::from("b.wav")]);
    }
}
