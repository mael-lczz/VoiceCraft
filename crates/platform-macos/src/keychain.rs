//! Secrets (AI provider API keys) in the user's login Keychain.

const SERVICE: &str = "com.voicecraft.app";
/// Service used before the app was renamed (keys saved then are moved on first read).
const LEGACY_SERVICE: &str = "com.craftvoice.app";

/// Keychain errors.
#[derive(Debug, thiserror::Error)]
#[error("keychain error: {0}")]
pub struct KeychainError(String);

/// Reads a secret. `Ok(None)` when absent.
pub fn get(account: &str) -> Result<Option<String>, KeychainError> {
    let current = read(SERVICE, account)?;
    if current.is_some() {
        return Ok(current);
    }
    let legacy = read(LEGACY_SERVICE, account)?;
    if let Some(secret) = &legacy {
        set(account, Some(secret))?;
        let _ = security_framework::passwords::delete_generic_password(LEGACY_SERVICE, account);
    }
    Ok(legacy)
}

fn read(service: &str, account: &str) -> Result<Option<String>, KeychainError> {
    match security_framework::passwords::get_generic_password(service, account) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|e| KeychainError(e.to_string())),
        Err(e) if e.code() == -25300 => Ok(None), // errSecItemNotFound
        Err(e) => Err(KeychainError(e.to_string())),
    }
}

/// Stores or replaces a secret; `None` deletes it.
pub fn set(account: &str, secret: Option<&str>) -> Result<(), KeychainError> {
    match secret {
        Some(s) => {
            security_framework::passwords::set_generic_password(SERVICE, account, s.as_bytes())
                .map_err(|e| KeychainError(e.to_string()))
        }
        None => match security_framework::passwords::delete_generic_password(SERVICE, account) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == -25300 => Ok(()),
            Err(e) => Err(KeychainError(e.to_string())),
        },
    }
}
