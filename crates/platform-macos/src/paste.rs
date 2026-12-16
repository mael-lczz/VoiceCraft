//! Frontmost app, pasteboard snapshot/restore and the simulated ⌘V.

use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting, NSWorkspace,
};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation};
use objc2_foundation::{NSArray, NSData, NSString};

/// The app that has keyboard focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontApp {
    pub pid: i32,
    pub bundle_id: Option<String>,
    pub name: Option<String>,
}

/// Returns the frontmost application.
pub fn frontmost_app() -> Option<FrontApp> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(FrontApp {
        pid: app.processIdentifier(),
        bundle_id: app.bundleIdentifier().map(|s| s.to_string()),
        name: app.localizedName().map(|s| s.to_string()),
    })
}

/// Everything that was on the general pasteboard, to put it back later.
#[derive(Debug)]
pub struct PasteboardSnapshot {
    items: Vec<Vec<(String, Vec<u8>)>>,
}

/// Current pasteboard change counter (increments on every write by anyone).
pub fn pasteboard_change_count() -> isize {
    NSPasteboard::generalPasteboard().changeCount()
}

/// Copies every item and type currently on the pasteboard.
pub fn snapshot_pasteboard() -> PasteboardSnapshot {
    let pb = NSPasteboard::generalPasteboard();
    let mut items = Vec::new();
    if let Some(list) = pb.pasteboardItems() {
        for item in list.iter() {
            let mut entries = Vec::new();
            for ty in item.types().iter() {
                if let Some(data) = item.dataForType(&ty) {
                    entries.push((ty.to_string(), data.to_vec()));
                }
            }
            items.push(entries);
        }
    }
    PasteboardSnapshot { items }
}

fn write_items(items: &[Vec<(String, Vec<u8>)>]) -> isize {
    let pb = NSPasteboard::generalPasteboard();
    pb.clearContents();
    let objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = items
        .iter()
        .map(|entries| {
            let item = NSPasteboardItem::new();
            for (ty, bytes) in entries {
                item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(ty));
            }
            ProtocolObject::from_retained(item)
        })
        .collect();
    pb.writeObjects(&NSArray::from_retained_slice(&objects));
    pb.changeCount()
}

/// Puts the snapshot back. Returns the new change count.
pub fn restore_pasteboard(snapshot: &PasteboardSnapshot) -> isize {
    write_items(&snapshot.items)
}

/// Replaces the pasteboard with plain text. Returns the new change count.
pub fn set_pasteboard_text(text: &str) -> isize {
    let pb = NSPasteboard::generalPasteboard();
    pb.clearContents();
    // SAFETY: reading an immutable framework constant.
    let ty = unsafe { NSPasteboardTypeString };
    pb.setString_forType(&NSString::from_str(text), ty);
    pb.changeCount()
}

const ANSI_V: u16 = 9;

/// Key code that produces "v" with the current keyboard layout (cached).
fn v_key_code() -> u16 {
    static CODE: OnceLock<u16> = OnceLock::new();
    *CODE.get_or_init(|| {
        (0u16..128)
            .find(|&code| char_for_key(code).as_deref() == Some("v"))
            .unwrap_or(ANSI_V)
    })
}

/// Key code typing `ch` (lower case) with the keyboard layout of the first call (cached).
pub fn key_code_for(ch: char) -> Option<u16> {
    static CODES: OnceLock<std::collections::HashMap<String, u16>> = OnceLock::new();
    let codes = CODES.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for code in 0u16..128 {
            if let Some(c) = char_for_key(code) {
                map.entry(c).or_insert(code);
            }
        }
        map
    });
    codes.get(&ch.to_lowercase().to_string()).copied()
}

/// Label of a key with the current keyboard layout (e.g. "A", "É", "1"), for printable keys.
pub fn key_label(code: u16) -> Option<String> {
    char_for_key(code)
        .map(|c| c.to_uppercase())
        .filter(|c| c.chars().all(|ch| !ch.is_control() && !ch.is_whitespace()))
}

fn char_for_key(code: u16) -> Option<String> {
    let event = CGEvent::new_keyboard_event(None, code, true)?;
    CGEvent::set_flags(Some(&event), CGEventFlags(0));
    let mut buf = [0u16; 4];
    let mut len: std::ffi::c_ulong = 0;
    // SAFETY: valid event; `buf` has room for 4 UTF-16 units and `len` is a valid out pointer.
    unsafe {
        CGEvent::keyboard_get_unicode_string(Some(&event), 4, &mut len, buf.as_mut_ptr());
    }
    let n = usize::try_from(len).unwrap_or(0).min(buf.len());
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]).to_lowercase())
}

/// Sends ⌘V to the frontmost app.
/// Presses Return (sends a message in chat apps).
pub fn send_return_key() -> bool {
    const RETURN: u16 = 36;
    let (Some(down), Some(up)) = (
        CGEvent::new_keyboard_event(None, RETURN, true),
        CGEvent::new_keyboard_event(None, RETURN, false),
    ) else {
        return false;
    };
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&down));
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&up));
    true
}

pub fn send_paste_shortcut() -> bool {
    let code = v_key_code();
    let (Some(down), Some(up)) = (
        CGEvent::new_keyboard_event(None, code, true),
        CGEvent::new_keyboard_event(None, code, false),
    ) else {
        return false;
    };
    CGEvent::set_flags(Some(&down), CGEventFlags::MaskCommand);
    CGEvent::set_flags(Some(&up), CGEventFlags::MaskCommand);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&down));
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&up));
    true
}
