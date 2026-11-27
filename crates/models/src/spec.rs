use std::sync::LazyLock;

const CATALOG: &str = include_str!("../data/parakeet-ultra.sha256");

/// One file of a model: relative path, size in bytes, SHA-256 (lowercase hex).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// A pinned model revision and its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: &'static str,
    pub repo: String,
    pub revision: String,
    pub files: Vec<ModelFile>,
}

static PARAKEET: LazyLock<ModelSpec> = LazyLock::new(|| ModelSpec {
    id: "parakeet-ultra",
    repo: "FluidInference/parakeet-ultra-coreml".to_owned(),
    revision: "95eaa59a39d4394f047a4dc5cce480388a60d1b6".to_owned(),
    files: parse_catalog(CATALOG),
});

/// Parses `"<sha256> <size> <path>"` lines; malformed lines are skipped.
fn parse_catalog(text: &str) -> Vec<ModelFile> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.trim().splitn(3, ' ');
            let sha256 = parts.next()?;
            let size = parts.next()?.parse().ok()?;
            let path = parts.next()?;
            (sha256.len() == 64).then(|| ModelFile {
                path: path.to_owned(),
                size,
                sha256: sha256.to_ascii_lowercase(),
            })
        })
        .collect()
}

impl ModelSpec {
    /// The pinned Parakeet Ultra model (D23).
    pub fn parakeet_ultra() -> &'static ModelSpec {
        &PARAKEET
    }

    /// Builds a custom spec (used by tests and future models).
    pub fn custom(id: &'static str, repo: &str, revision: &str, files: Vec<ModelFile>) -> Self {
        Self {
            id,
            repo: repo.to_owned(),
            revision: revision.to_owned(),
            files,
        }
    }

    /// Sum of all file sizes.
    pub fn total_size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Download URL of a file at the pinned revision.
    pub fn url(&self, file: &ModelFile) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, file.path
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_catalog_parses() {
        let spec = ModelSpec::parakeet_ultra();
        assert_eq!(spec.files.len(), 19);
        let sum: u64 = spec.files.iter().map(|f| f.size).sum();
        assert_eq!(spec.total_size(), sum);
        let w = spec
            .files
            .iter()
            .find(|f| f.path == "Encoder.mlmodelc/weights/weight.bin");
        assert_eq!(w.map(|f| f.size), Some(594_211_328));
    }

    #[test]
    fn url_is_pinned() {
        let spec = ModelSpec::parakeet_ultra();
        let url = spec.url(&spec.files[0]);
        assert!(url.starts_with(
            "https://huggingface.co/FluidInference/parakeet-ultra-coreml/resolve/95eaa59a39d4394f047a4dc5cce480388a60d1b6/"
        ));
        assert!(url.ends_with(&spec.files[0].path));
    }

    #[test]
    fn malformed_lines_are_skipped() {
        assert!(parse_catalog("nothex 12 a\n\nabc").is_empty());
    }
}
