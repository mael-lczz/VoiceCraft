//! Engine registry. Parakeet Ultra is the permanent primary engine: no API can change that.

/// Known engines. Only Parakeet is implemented in v0.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineId {
    ParakeetUltra,
    WhisperLargeV3Turbo,
    AppleSpeech,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineRole {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    #[error("the primary engine cannot be changed")]
    PrimaryLocked,
    #[error("engine already registered")]
    AlreadyPresent,
    #[error("engine not registered")]
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineEntry {
    pub id: EngineId,
    pub role: EngineRole,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineRegistry {
    /// Secondary engines only; the primary is implicit and always enabled.
    secondaries: Vec<(EngineId, bool)>,
}

impl Default for EngineRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineRegistry {
    pub fn new() -> Self {
        Self {
            secondaries: Vec::new(),
        }
    }

    /// Rebuilds the registry from saved settings. Parakeet entries (disabled, duplicated or
    /// listed first) are ignored: Parakeet is always the enabled primary. Duplicates are dropped.
    pub fn from_saved(list: &[(EngineId, bool)]) -> Self {
        let mut reg = Self::new();
        for &(id, enabled) in list {
            if reg.add_secondary(id).is_ok() {
                // Cannot fail: the engine was just added.
                let _ = reg.set_enabled(id, enabled);
            }
        }
        reg
    }

    pub fn primary(&self) -> EngineId {
        EngineId::ParakeetUltra
    }

    pub fn add_secondary(&mut self, id: EngineId) -> Result<(), RegistryError> {
        if id == EngineId::ParakeetUltra {
            return Err(RegistryError::PrimaryLocked);
        }
        if self.secondaries.iter().any(|(e, _)| *e == id) {
            return Err(RegistryError::AlreadyPresent);
        }
        self.secondaries.push((id, true));
        Ok(())
    }

    pub fn remove(&mut self, id: EngineId) -> Result<(), RegistryError> {
        if id == EngineId::ParakeetUltra {
            return Err(RegistryError::PrimaryLocked);
        }
        let before = self.secondaries.len();
        self.secondaries.retain(|(e, _)| *e != id);
        if self.secondaries.len() == before {
            return Err(RegistryError::NotFound);
        }
        Ok(())
    }

    pub fn set_enabled(&mut self, id: EngineId, enabled: bool) -> Result<(), RegistryError> {
        if id == EngineId::ParakeetUltra {
            return if enabled {
                Ok(())
            } else {
                Err(RegistryError::PrimaryLocked)
            };
        }
        match self.secondaries.iter_mut().find(|(e, _)| *e == id) {
            Some(entry) => {
                entry.1 = enabled;
                Ok(())
            }
            None => Err(RegistryError::NotFound),
        }
    }

    /// All engines, primary first.
    pub fn engines(&self) -> Vec<EngineEntry> {
        let mut v = vec![EngineEntry {
            id: EngineId::ParakeetUltra,
            role: EngineRole::Primary,
            enabled: true,
        }];
        v.extend(self.secondaries.iter().map(|&(id, enabled)| EngineEntry {
            id,
            role: EngineRole::Secondary,
            enabled,
        }));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EngineId::*;

    fn primary_ok(r: &EngineRegistry) -> bool {
        let e = r.engines();
        r.primary() == ParakeetUltra
            && e[0].id == ParakeetUltra
            && e[0].role == EngineRole::Primary
            && e[0].enabled
            && e.iter().filter(|x| x.role == EngineRole::Primary).count() == 1
    }

    #[test]
    fn parakeet_cannot_be_removed() {
        let mut r = EngineRegistry::new();
        assert_eq!(r.remove(ParakeetUltra), Err(RegistryError::PrimaryLocked));
        assert!(primary_ok(&r));
        let r = EngineRegistry::from_saved(&[(AppleSpeech, true)]);
        assert!(primary_ok(&r));
    }

    #[test]
    fn parakeet_cannot_be_disabled() {
        let mut r = EngineRegistry::new();
        assert_eq!(
            r.set_enabled(ParakeetUltra, false),
            Err(RegistryError::PrimaryLocked)
        );
        assert!(primary_ok(&r));
        let r = EngineRegistry::from_saved(&[(ParakeetUltra, false)]);
        assert!(primary_ok(&r));
    }

    #[test]
    fn parakeet_cannot_be_replaced_as_primary() {
        let mut r = EngineRegistry::new();
        assert_eq!(
            r.add_secondary(ParakeetUltra),
            Err(RegistryError::PrimaryLocked)
        );
        // Lists that omit Parakeet, disable it, or put another engine first.
        for list in [
            vec![],
            vec![(WhisperLargeV3Turbo, true)],
            vec![(ParakeetUltra, false), (WhisperLargeV3Turbo, true)],
            vec![(WhisperLargeV3Turbo, true), (ParakeetUltra, true)],
            vec![(AppleSpeech, true), (WhisperLargeV3Turbo, false)],
        ] {
            let r = EngineRegistry::from_saved(&list);
            assert!(primary_ok(&r), "{list:?}");
            assert_eq!(
                r.engines().len(),
                1 + list.iter().filter(|(e, _)| *e != ParakeetUltra).count()
            );
        }
    }

    #[test]
    fn secondaries_can_be_managed() {
        let mut r = EngineRegistry::new();
        assert_eq!(r.add_secondary(AppleSpeech), Ok(()));
        assert_eq!(
            r.add_secondary(AppleSpeech),
            Err(RegistryError::AlreadyPresent)
        );
        assert_eq!(r.set_enabled(AppleSpeech, false), Ok(()));
        assert!(!r.engines()[1].enabled);
        assert_eq!(r.remove(AppleSpeech), Ok(()));
        assert_eq!(r.remove(AppleSpeech), Err(RegistryError::NotFound));
        assert_eq!(r.set_enabled(ParakeetUltra, true), Ok(()));
    }

    #[test]
    fn from_saved_keeps_secondary_state_and_drops_duplicates() {
        let r = EngineRegistry::from_saved(&[
            (WhisperLargeV3Turbo, false),
            (WhisperLargeV3Turbo, true),
        ]);
        let e = r.engines();
        assert_eq!(e.len(), 2);
        assert!(!e[1].enabled);
    }
}
