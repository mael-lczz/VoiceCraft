//! Windows that stay put on every desktop (Space): the recording pill and the floating meeting
//! panel.
//!
//! macOS forgets that a window belongs to every desktop when it is ordered out and back in
//! (measured on macOS 27: the window comes back on the current desktop only, while its
//! `collectionBehavior` still says "all"). So the setting is applied again when a window is
//! shown, and checked each time the user changes desktops.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSPanel, NSWindow, NSWindowCollectionBehavior, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification,
};
use objc2_foundation::{NSNotification, NSObjectProtocol, NSOperationQueue};

use crate::shell::on_main_later;

/// On every desktop and over full-screen apps, without moving along during the switch, and left
/// out of the window cycle.
pub(crate) fn sticky() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::IgnoresCycle
}

/// Puts `window` on every desktop, even when its setting already says so.
pub(crate) fn pin(window: &NSWindow) {
    // Setting the value it already has does nothing: go through the default one.
    window.setCollectionBehavior(NSWindowCollectionBehavior::Default);
    window.setCollectionBehavior(sticky());
}

/// Puts a shown `window` back on every desktop when it is missing from the current one.
/// Returns whether it was missing.
pub(crate) fn repair(window: &NSWindow) -> bool {
    if !window.isVisible() || window.isOnActiveSpace() {
        return false;
    }
    pin(window);
    window.orderFrontRegardless();
    true
}

thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    /// Titles of the (non-panel) windows kept on every desktop.
    static TITLES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static PANELS: RefCell<Vec<Retained<NSPanel>>> = const { RefCell::new(Vec::new()) };
}

/// Keeps `panel` on every desktop for the whole session.
pub(crate) fn keep_panel(panel: &Retained<NSPanel>) {
    pin(panel);
    PANELS.with(|p| p.borrow_mut().push(panel.clone()));
    watch();
}

/// Windows titled `title` (panels of the system are left alone).
fn titled(mtm: MainThreadMarker, title: &str) -> Vec<Retained<NSWindow>> {
    use objc2::ClassType;
    NSApplication::sharedApplication(mtm)
        .windows()
        .iter()
        .filter(|w| !w.isKindOfClass(NSPanel::class()) && w.title().to_string() == title)
        .collect()
}

/// Shows the window titled `title` on every desktop (Space), also over full-screen apps, and
/// keeps it there when the user changes desktops. Main thread only; returns false when the
/// window does not exist (yet) or off the main thread.
pub fn set_window_on_all_spaces(title: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let windows = titled(mtm, title);
    for window in &windows {
        if window.collectionBehavior() != sticky() {
            pin(window);
        }
        repair(window);
    }
    TITLES.with(|t| {
        let mut t = t.borrow_mut();
        if !t.iter().any(|x| x == title) {
            t.push(title.to_owned());
        }
    });
    watch();
    !windows.is_empty()
}

/// Checks every kept window now and shortly after (the switch is animated).
fn check(mtm: MainThreadMarker) {
    PANELS.with(|p| {
        for panel in p.borrow().iter() {
            repair(panel);
        }
    });
    let titles = TITLES.with(|t| t.borrow().clone());
    for title in titles {
        for window in titled(mtm, &title) {
            repair(&window);
        }
    }
}

/// Starts watching desktop changes (once).
fn watch() {
    if WATCHING.with(|w| w.replace(true)) {
        return;
    }
    let block = RcBlock::new(|_n: NonNull<NSNotification>| {
        if let Some(mtm) = MainThreadMarker::new() {
            check(mtm);
            on_main_later(check);
        }
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the block runs on the main queue, where all the windows are used; the observer is
    // kept by the notification centre for the whole session.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceActiveSpaceDidChangeNotification),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        );
    }
}
