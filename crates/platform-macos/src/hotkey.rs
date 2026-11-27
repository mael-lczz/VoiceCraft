//! Global keyboard listener (Core Graphics event tap) on its own thread and run loop.
//!
//! The decision whether to swallow an event is made synchronously by the caller's
//! closure, so the configured shortcut never reaches the frontmost app.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc;

use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventMask, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType,
};

/// Kind of keyboard event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    Down,
    Up,
    /// A modifier key was pressed or released.
    FlagsChanged,
}

/// Modifier keys held during an event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    pub command: bool,
    pub option: bool,
    pub control: bool,
    pub shift: bool,
    pub function: bool,
}

/// One keyboard event seen by the tap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub kind: KeyKind,
    pub key_code: u16,
    pub modifiers: KeyModifiers,
    pub is_repeat: bool,
}

/// Errors when starting the tap.
#[derive(Debug, thiserror::Error)]
pub enum HotkeyError {
    /// macOS refused to create the tap (Accessibility / Input Monitoring not granted).
    #[error("keyboard access not granted")]
    NotPermitted,
    #[error("could not start the keyboard thread: {0}")]
    Thread(String),
}

/// Handler: returns `true` to swallow the event.
pub type KeyHandler = Box<dyn Fn(KeyEvent) -> bool + Send + 'static>;

struct TapContext {
    handler: KeyHandler,
    port: Option<CFRetained<CFMachPort>>,
}

/// Handle to the running keyboard listener (lives for the whole app session).
#[derive(Debug)]
pub struct HotkeyTap {
    _thread: std::thread::JoinHandle<()>,
}

fn modifiers(flags: CGEventFlags) -> KeyModifiers {
    KeyModifiers {
        command: flags.contains(CGEventFlags::MaskCommand),
        option: flags.contains(CGEventFlags::MaskAlternate),
        control: flags.contains(CGEventFlags::MaskControl),
        shift: flags.contains(CGEventFlags::MaskShift),
        function: flags.contains(CGEventFlags::MaskSecondaryFn),
    }
}

unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    ty: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `user_info` is the leaked `TapContext` created in `start`, valid forever.
    let ctx = unsafe { &*(user_info as *const TapContext) };
    if ty == CGEventType::TapDisabledByTimeout || ty == CGEventType::TapDisabledByUserInput {
        if let Some(port) = &ctx.port {
            CGEvent::tap_enable(port, true);
        }
        return event.as_ptr();
    }
    let kind = if ty == CGEventType::KeyDown {
        KeyKind::Down
    } else if ty == CGEventType::KeyUp {
        KeyKind::Up
    } else if ty == CGEventType::FlagsChanged {
        KeyKind::FlagsChanged
    } else {
        return event.as_ptr();
    };
    // SAFETY: Core Graphics passes a valid event for the duration of the callback.
    let ev = unsafe { event.as_ref() };
    let key_code = CGEvent::integer_value_field(Some(ev), CGEventField::KeyboardEventKeycode);
    let repeat = CGEvent::integer_value_field(Some(ev), CGEventField::KeyboardEventAutorepeat);
    let key = KeyEvent {
        kind,
        key_code: u16::try_from(key_code).unwrap_or(u16::MAX),
        modifiers: modifiers(CGEvent::flags(Some(ev))),
        is_repeat: repeat != 0,
    };
    let swallow = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (ctx.handler)(key)))
        .unwrap_or(false);
    if swallow {
        std::ptr::null_mut()
    } else {
        event.as_ptr()
    }
}

fn mask(ty: CGEventType) -> CGEventMask {
    1 << ty.0
}

impl HotkeyTap {
    /// Starts the listener thread. Fails if macOS denies keyboard access.
    pub fn start(handler: KeyHandler) -> Result<Self, HotkeyError> {
        let (tx, rx) = mpsc::channel::<Result<(), HotkeyError>>();
        let thread = std::thread::Builder::new()
            .name("cv-hotkey".into())
            .spawn(move || {
                let ctx: &'static mut TapContext = Box::leak(Box::new(TapContext {
                    handler,
                    port: None,
                }));
                let events = mask(CGEventType::KeyDown)
                    | mask(CGEventType::KeyUp)
                    | mask(CGEventType::FlagsChanged);
                // SAFETY: `callback` matches the expected signature; `ctx` outlives the tap.
                let port = unsafe {
                    CGEvent::tap_create(
                        CGEventTapLocation::SessionEventTap,
                        CGEventTapPlacement::HeadInsertEventTap,
                        CGEventTapOptions::Default,
                        events,
                        Some(callback),
                        (ctx as *mut TapContext).cast(),
                    )
                };
                let Some(port) = port else {
                    let _ = tx.send(Err(HotkeyError::NotPermitted));
                    return;
                };
                let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else {
                    let _ = tx.send(Err(HotkeyError::NotPermitted));
                    return;
                };
                let Some(run_loop) = CFRunLoop::current() else {
                    let _ = tx.send(Err(HotkeyError::Thread("no run loop".into())));
                    return;
                };
                // SAFETY: reading an immutable framework constant.
                run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
                CGEvent::tap_enable(&port, true);
                ctx.port = Some(port);
                let _ = tx.send(Ok(()));
                CFRunLoop::run();
            })
            .map_err(|e| HotkeyError::Thread(e.to_string()))?;
        rx.recv()
            .map_err(|e| HotkeyError::Thread(e.to_string()))??;
        Ok(Self { _thread: thread })
    }
}
