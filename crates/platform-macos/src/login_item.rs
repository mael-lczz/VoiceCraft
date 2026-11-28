//! Open at login through `SMAppService` (ServiceManagement, macOS 13+).
//!
//! This only works from the installed, signed app bundle: when run from `cargo run` or an
//! example the status is `NotFound` and registering fails with an error.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::NSError;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// Errors from changing the login item.
#[derive(Debug, thiserror::Error)]
pub enum LoginItemError {
    #[error("the login item service is not available on this system")]
    Unavailable,
    #[error("could not change the login item: {0}")]
    Failed(String),
}

/// Registration state of the main app as a login item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    NotRegistered,
    Enabled,
    RequiresApproval,
    NotFound,
}

/// Maps the raw `SMAppServiceStatus` value.
fn parse_status(raw: isize) -> Status {
    match raw {
        0 => Status::NotRegistered,
        1 => Status::Enabled,
        2 => Status::RequiresApproval,
        _ => Status::NotFound,
    }
}

fn service() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"SMAppService")?;
    // SAFETY: `+mainAppService` takes no arguments and returns a retained SMAppService.
    unsafe { msg_send![class, mainAppService] }
}

fn status() -> Status {
    let Some(service) = service() else {
        return Status::NotFound;
    };
    // SAFETY: `-status` returns an NSInteger.
    let raw: isize = unsafe { msg_send![&*service, status] };
    parse_status(raw)
}

/// True when the app is registered and approved to open at login.
pub fn is_enabled() -> bool {
    status() == Status::Enabled
}

/// True when the user must approve the item in System Settings › Login Items.
pub fn needs_approval() -> bool {
    status() == Status::RequiresApproval
}

/// Registers or unregisters the app as a login item.
pub fn set_enabled(on: bool) -> Result<(), LoginItemError> {
    let service = service().ok_or(LoginItemError::Unavailable)?;
    let result: Result<(), Retained<NSError>> = if on {
        // SAFETY: `-registerAndReturnError:` follows the NSError out-parameter convention.
        unsafe { msg_send![&*service, registerAndReturnError: _] }
    } else {
        // SAFETY: `-unregisterAndReturnError:` follows the NSError out-parameter convention.
        unsafe { msg_send![&*service, unregisterAndReturnError: _] }
    };
    result.map_err(|e| LoginItemError::Failed(e.localizedDescription().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping() {
        assert_eq!(parse_status(0), Status::NotRegistered);
        assert_eq!(parse_status(1), Status::Enabled);
        assert_eq!(parse_status(2), Status::RequiresApproval);
        assert_eq!(parse_status(3), Status::NotFound);
        assert_eq!(parse_status(-1), Status::NotFound);
    }
}
