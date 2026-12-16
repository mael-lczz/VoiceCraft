//! Native app shell pieces: main-thread dispatch, activation and the menu-bar item.
//! The recording pill lives in `pill.rs`.

use std::cell::RefCell;
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem, NSStatusBar,
};
use objc2_foundation::NSString;

/// Runs `f` on the main thread (asynchronously when called from another thread).
pub fn on_main(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if let Some(mtm) = MainThreadMarker::new() {
        f(mtm);
    } else {
        dispatch2::DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                f(mtm);
            }
        });
    }
}

/// Hides the Dock icon (menu-bar app). Must run on the main thread.
pub fn set_accessory_app(mtm: MainThreadMarker) {
    NSApplication::sharedApplication(mtm)
        .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
}

type ReopenCallback = Box<dyn Fn() + Send + Sync>;
static REOPEN_CALLBACK: OnceLock<ReopenCallback> = OnceLock::new();

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CVReopenHandler"]
    struct ReopenHandler;

    impl ReopenHandler {
        /// The "reopen" Apple event: the Dock icon was clicked while the app runs.
        #[unsafe(method(handleReopen:withReplyEvent:))]
        fn handle_reopen(&self, _event: &AnyObject, _reply: &AnyObject) {
            if let Some(cb) = REOPEN_CALLBACK.get() {
                cb();
            }
        }
    }
);

thread_local! {
    static REOPEN_HANDLER: RefCell<Option<Retained<ReopenHandler>>> = const { RefCell::new(None) };
}

/// Shows the app in the Dock (`true`) or only in the menu bar (`false`). The first call
/// installs `on_reopen`, run on the main thread when the Dock icon is clicked.
pub fn set_dock_visible(visible: bool, on_reopen: impl Fn() + Send + Sync + 'static) {
    let _ = REOPEN_CALLBACK.set(Box::new(on_reopen));
    // Later, not now: at launch the window library sets its own policy once the loop runs.
    on_main_later(move |mtm| {
        REOPEN_HANDLER.with(|h| {
            if h.borrow().is_some() {
                return;
            }
            let this = ReopenHandler::alloc(mtm).set_ivars(());
            // SAFETY: plain NSObject initialisation.
            let handler: Retained<ReopenHandler> = unsafe { msg_send![super(this), init] };
            // 'aevt' / 'rapp' (kCoreEventClass / kAEReopenApplication).
            const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
            const REOPEN_APPLICATION: u32 = u32::from_be_bytes(*b"rapp");
            // SAFETY: the handler implements the selector with the expected two object
            // arguments, and is kept alive for the whole session (REOPEN_HANDLER).
            unsafe {
                let manager = objc2_foundation::NSAppleEventManager::sharedAppleEventManager();
                let target: &AnyObject = &handler;
                let _: () = msg_send![
                    &*manager,
                    setEventHandler: target,
                    andSelector: sel!(handleReopen:withReplyEvent:),
                    forEventClass: CORE_EVENT_CLASS,
                    andEventID: REOPEN_APPLICATION
                ];
            }
            *h.borrow_mut() = Some(handler);
        });
        let policy = if visible {
            NSApplicationActivationPolicy::Regular
        } else {
            NSApplicationActivationPolicy::Accessory
        };
        let app = NSApplication::sharedApplication(mtm);
        if app.activationPolicy() != policy {
            app.setActivationPolicy(policy);
        }
    });
}

/// Brings the app to the front (used when opening a window from the pill or the menu).
pub fn activate_app() {
    on_main(|mtm| {
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    });
}

// ---------------------------------------------------------------------------------------------
// Menu-bar item

/// One entry of the menu-bar menu. `tag == 0` with an empty title is a separator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub tag: isize,
    pub title: String,
    pub enabled: bool,
}

impl MenuEntry {
    /// A separator line.
    pub fn separator() -> Self {
        Self {
            tag: 0,
            title: String::new(),
            enabled: false,
        }
    }
}

type MenuCallback = Box<dyn Fn(isize) + Send + Sync>;
static MENU_CALLBACK: OnceLock<MenuCallback> = OnceLock::new();

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CVMenuTarget"]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(menuAction:))]
        fn menu_action(&self, sender: &NSMenuItem) {
            if let Some(cb) = MENU_CALLBACK.get() {
                cb(sender.tag());
            }
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: plain NSObject initialisation.
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    static QUIT_TARGET: RefCell<Option<Retained<MenuTarget>>> = const { RefCell::new(None) };
}

/// Makes the app menu's "Quit" (⌘Q) go through the menu-bar callback with `tag` instead of
/// ending the app at once, so the app can ask first (a meeting recording…). Main thread only;
/// returns whether such an item was found (the window library adds its menu once running).
pub fn route_quit_item(mtm: MainThreadMarker, tag: isize) -> bool {
    fn visit(menu: &NSMenu, target: &MenuTarget, tag: isize) -> bool {
        let mut found = false;
        for item in menu.itemArray().iter() {
            if item.action() == Some(sel!(terminate:)) {
                // SAFETY: the target is kept alive in QUIT_TARGET for the life of the app, and
                // implements `menuAction:`.
                unsafe {
                    item.setTarget(Some(target));
                    item.setAction(Some(sel!(menuAction:)));
                }
                item.setTag(tag);
                found = true;
            }
            if let Some(sub) = item.submenu() {
                found |= visit(&sub, target, tag);
            }
        }
        found
    }
    let Some(main) = NSApplication::sharedApplication(mtm).mainMenu() else {
        return false;
    };
    QUIT_TARGET.with(|slot| {
        let mut slot = slot.borrow_mut();
        let target = slot.get_or_insert_with(|| MenuTarget::new(mtm));
        visit(&main, target, tag)
    })
}

/// Identity of the menu-bar item, remembered by macOS (position, visibility).
const STATUS_ITEM_NAME: &str = "VoiceCraft";

/// Argument given to the app by [`reopen_as_own_app`].
pub const REOPENED_ARG: &str = "--reopened";

/// macOS files what an app shows (its menu-bar item, its permissions) under the app that started
/// it when it was started from inside another one (a terminal, a development tool): the item is
/// then listed with that app's name and without our icon. When that is the case, opens the app
/// again the normal way and returns true: this process must end.
pub fn reopen_as_own_app() -> bool {
    /// Parent of every app opened by the Finder, the Dock, `open` or an update.
    const LAUNCHD: u32 = 1;
    let bundle = bundle_path();
    let reopened = std::env::args().any(|a| a == REOPENED_ARG);
    // Development runs (preview, snapshots) pass VOICECRAFT_… variables that would be lost.
    let development =
        std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("VOICECRAFT_"));
    if std::os::unix::process::parent_id() == LAUNCHD
        || reopened
        || development
        || !bundle.ends_with(".app")
    {
        return false;
    }
    std::process::Command::new("/usr/bin/open")
        .args(["-n", &bundle, "--args", REOPENED_ARG])
        .status()
        .is_ok_and(|s| s.success())
}

struct MenuBar {
    item: Retained<objc2_app_kit::NSStatusItem>,
    target: Retained<MenuTarget>,
}

thread_local! {
    static MENU_BAR: RefCell<Option<MenuBar>> = const { RefCell::new(None) };
}

fn build_menu(
    mtm: MainThreadMarker,
    target: &MenuTarget,
    entries: &[MenuEntry],
) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for e in entries {
        if e.title.is_empty() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            continue;
        }
        // SAFETY: valid title, selector implemented by `MenuTarget`, empty key equivalent.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(&e.title),
                Some(sel!(menuAction:)),
                &NSString::from_str(""),
            )
        };
        item.setTag(e.tag);
        item.setEnabled(e.enabled);
        // SAFETY: the target outlives the menu (both stored in MENU_BAR).
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
    }
    menu
}

/// Creates the menu-bar item. `on_select(tag)` runs on the main thread.
pub fn menubar_install(
    accessibility_label: String,
    entries: Vec<MenuEntry>,
    on_select: impl Fn(isize) + Send + Sync + 'static,
) {
    let _ = MENU_CALLBACK.set(Box::new(on_select));
    // Created once the AppKit event loop runs, so the status bar is ready.
    on_main_later(move |mtm| {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
        // A fixed identity of its own (instead of "Item-0"), so macOS lists it as VoiceCraft.
        item.setAutosaveName(Some(&NSString::from_str(STATUS_ITEM_NAME)));
        item.setVisible(true);
        if let Some(button) = item.button(mtm) {
            button.setToolTip(Some(&NSString::from_str(&accessibility_label)));
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("waveform"),
                Some(&NSString::from_str(&accessibility_label)),
            );
            if let Some(image) = image {
                image.setTemplate(true);
                button.setImage(Some(&image));
            } else {
                button.setTitle(&NSString::from_str(&accessibility_label));
            }
        }
        let target = MenuTarget::new(mtm);
        item.setMenu(Some(&build_menu(mtm, &target, &entries)));
        MENU_BAR.with(|m| *m.borrow_mut() = Some(MenuBar { item, target }));
    });
}

/// Replaces the menu entries (language change, meeting started…).
pub fn menubar_update(entries: Vec<MenuEntry>) {
    on_main(move |mtm| {
        MENU_BAR.with(|m| {
            if let Some(bar) = m.borrow().as_ref() {
                bar.item
                    .setMenu(Some(&build_menu(mtm, &bar.target, &entries)));
            }
        });
    });
}

/// First preferred language of the user (e.g. "fr-FR"), "en" if unknown.
pub fn preferred_language() -> String {
    objc2_foundation::NSLocale::preferredLanguages()
        .firstObject()
        .map_or_else(|| "en".to_owned(), |s| s.to_string())
}

/// Plays a built-in system sound ("Tink", "Pop"…) at `volume` (0–1).
pub fn play_sound(name: &'static str, volume: f32) {
    on_main(move |_| {
        if let Some(sound) = objc2_app_kit::NSSound::soundNamed(&NSString::from_str(name)) {
            sound.setVolume(volume.clamp(0.0, 1.0));
            sound.play();
        }
    });
}

/// Runs the AppKit event loop (used by the headless development mode).
pub fn run_app_loop(mtm: MainThreadMarker) {
    NSApplication::sharedApplication(mtm).run();
}

/// Formats a Unix-ms timestamp as local "yyyy-MM-dd HH:mm".
pub fn format_local_datetime(ms: i64) -> String {
    let date = objc2_foundation::NSDate::dateWithTimeIntervalSince1970(ms as f64 / 1000.0);
    let fmt = objc2_foundation::NSDateFormatter::new();
    fmt.setDateFormat(Some(&NSString::from_str("yyyy-MM-dd HH:mm")));
    fmt.stringFromDate(&date).to_string()
}

/// Queues `f` on the main thread, to run once the event loop is running.
pub fn on_main_later(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            f(mtm);
        }
    });
}

/// Path of the running .app bundle (or of the executable folder outside a bundle).
pub fn bundle_path() -> String {
    objc2_foundation::NSBundle::mainBundle()
        .bundlePath()
        .to_string()
}

// ---------------------------------------------------------------------------------------------
// File chooser

/// Shows the system "Open" dialog for one audio or video file. Main thread only (returns
/// `None` elsewhere, or when the user cancels).
pub fn choose_media_file(title: &str) -> Option<std::path::PathBuf> {
    choose_file(title, MEDIA_EXTENSIONS)
}

/// Shows the system "Open" dialog for one file with one of `extensions`. Main thread only.
pub fn choose_file(title: &str, extensions: &[&str]) -> Option<std::path::PathBuf> {
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
    let mtm = MainThreadMarker::new()?;
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setMessage(Some(&NSString::from_str(title)));
    let extensions: Vec<Retained<NSString>> =
        extensions.iter().map(|e| NSString::from_str(e)).collect();
    let types = objc2_foundation::NSArray::from_retained_slice(&extensions);
    // File extensions: the deprecated but still supported API needs no extra framework.
    #[allow(deprecated)]
    panel.setAllowedFileTypes(Some(&types));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let url = panel.URLs().firstObject()?;
    url.path().map(|p| std::path::PathBuf::from(p.to_string()))
}

/// Shows the system "Save" dialog proposing `default_name`. Main thread only (returns `None`
/// elsewhere, or when the user cancels).
pub fn choose_save_path(title: &str, default_name: &str) -> Option<std::path::PathBuf> {
    use objc2_app_kit::{NSModalResponseOK, NSSavePanel};
    let mtm = MainThreadMarker::new()?;
    let panel = NSSavePanel::savePanel(mtm);
    panel.setMessage(Some(&NSString::from_str(title)));
    panel.setNameFieldStringValue(&NSString::from_str(default_name));
    panel.setCanCreateDirectories(true);
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let url = panel.URL()?;
    url.path().map(|p| std::path::PathBuf::from(p.to_string()))
}

/// Extensions offered by [`choose_media_file`] (and accepted when files are dropped).
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp3", "m4a", "wav", "aif", "aiff", "caf", "aac", "flac", "mp4", "m4v", "mov", "3gp",
];

/// Opens a folder in the Finder (created first if it does not exist yet).
pub fn open_folder(path: &std::path::Path) -> bool {
    let _ = std::fs::create_dir_all(path);
    let url =
        objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url)
}

/// Opens a file with the default app for its type (Listen to a recording).
pub fn open_file(path: &std::path::Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let url =
        objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url)
}

/// Shows a file selected in a Finder window.
pub fn reveal_in_finder(path: &std::path::Path) -> bool {
    if !path.exists() {
        return false;
    }
    let url =
        objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let urls = objc2_foundation::NSArray::from_retained_slice(&[url]);
    objc2_app_kit::NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&urls);
    true
}

/// Makes the window titled `title` invisible and click-through (`ghost = true`) or brings it
/// back. Unlike hiding (`orderOut`), an invisible window keeps receiving display cycles, so the
/// windows drawn from it (the floating meeting panel) keep updating and can reopen.
pub fn set_window_ghost(title: &str, ghost: bool) {
    let title = title.to_owned();
    on_main(move |mtm| {
        use objc2::ClassType;
        use objc2_app_kit::{NSPanel, NSWindowCollectionBehavior};
        use objc2_foundation::NSObjectProtocol;
        let app = NSApplication::sharedApplication(mtm);
        for window in app.windows().iter() {
            if window.isKindOfClass(NSPanel::class()) || window.title().to_string() != title {
                continue;
            }
            if ghost {
                window.setAlphaValue(0.0);
                window.setIgnoresMouseEvents(true);
                window.setExcludedFromWindowsMenu(true);
                // On every desktop, so the floating panel drawn from its frames keeps updating
                // when the user switches desktops.
                window.setCollectionBehavior(
                    NSWindowCollectionBehavior::Transient
                        | NSWindowCollectionBehavior::IgnoresCycle
                        | NSWindowCollectionBehavior::CanJoinAllSpaces,
                );
                window.orderBack(None);
            } else {
                window.setAlphaValue(1.0);
                window.setIgnoresMouseEvents(false);
                window.setExcludedFromWindowsMenu(false);
                window.setCollectionBehavior(NSWindowCollectionBehavior::Managed);
                window.makeKeyAndOrderFront(None);
            }
        }
    });
}

/// One line per app window (title, desktop behaviour bits, alpha, visible, on this desktop),
/// for the diagnostic log and window checks. Main thread only (empty otherwise).
pub fn window_report() -> Vec<String> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    NSApplication::sharedApplication(mtm)
        .windows()
        .iter()
        .map(|w| {
            format!(
                "{:?} behavior={:#x} alpha={} visible={} active_space={} level={}",
                w.title().to_string(),
                w.collectionBehavior().0,
                w.alphaValue(),
                w.isVisible(),
                w.isOnActiveSpace(),
                w.level()
            )
        })
        .collect()
}

/// Gives the keyboard back to the app used before (after the main window was put away).
pub fn deactivate_app() {
    on_main(|mtm| NSApplication::sharedApplication(mtm).deactivate());
}

/// The macOS version, e.g. "15.2" (or "15.2.1").
pub fn macos_version() -> String {
    let v = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    if v.patchVersion > 0 {
        format!("{}.{}.{}", v.majorVersion, v.minorVersion, v.patchVersion)
    } else {
        format!("{}.{}", v.majorVersion, v.minorVersion)
    }
}

/// Part of the screen with the menu bar that windows may use (without the menu bar and the
/// Dock), in points from the top-left corner of the main display: `[x, y, width, height]`.
/// Main thread only (`None` otherwise, or without a screen).
pub fn usable_screen_area() -> Option<[f32; 4]> {
    use objc2_app_kit::NSScreen;
    let mtm = MainThreadMarker::new()?;
    let visible = NSScreen::mainScreen(mtm)?.visibleFrame();
    // AppKit counts from the bottom of the main display; windows are placed from its top.
    let display_height = NSScreen::screens(mtm).firstObject()?.frame().size.height;
    let top = display_height - (visible.origin.y + visible.size.height);
    #[allow(clippy::cast_possible_truncation)] // screen sizes in points fit an f32
    Some([
        visible.origin.x as f32,
        top as f32,
        visible.size.width as f32,
        visible.size.height as f32,
    ])
}
