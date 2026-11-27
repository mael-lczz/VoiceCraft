//! Native app shell pieces: main-thread dispatch, activation, the menu-bar item and the
//! recording pill (a non-activating floating panel, so pasting still targets the user's app).

use std::cell::RefCell;
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSApplication, NSApplicationActivationPolicy,
    NSBackingStoreType, NSColor, NSEvent, NSFont, NSFontWeightMedium, NSImage, NSMenu, NSMenuItem,
    NSPanel, NSScreen, NSStatusBar, NSTextField, NSView, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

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

struct MenuBar {
    item: Retained<objc2_app_kit::NSStatusItem>,
    target: Retained<MenuTarget>,
}

thread_local! {
    static MENU_BAR: RefCell<Option<MenuBar>> = const { RefCell::new(None) };
    static PILL: RefCell<Option<Pill>> = const { RefCell::new(None) };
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
        if let Some(button) = item.button(mtm) {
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

// ---------------------------------------------------------------------------------------------
// Recording pill

/// How the pill was activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillClick {
    Primary,
    Secondary,
    Accessibility,
}

/// What the pill shows.
#[derive(Debug, Clone, PartialEq)]
pub enum PillContent {
    Hidden,
    /// Dictation in progress: red dot, level bar, short label.
    Recording {
        level: f32,
        label: String,
    },
    /// Short status text (transcribing, notices).
    Text {
        label: String,
    },
    /// A meeting is being recorded. `hint` is the VoiceOver description of the click action.
    Meeting {
        label: String,
        hint: String,
    },
}

type PillCallback = Box<dyn Fn(PillClick) + Send + Sync>;
static PILL_CALLBACK: OnceLock<PillCallback> = OnceLock::new();

fn fire(click: PillClick) {
    if let Some(cb) = PILL_CALLBACK.get() {
        cb(click);
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CVPillView"]
    struct PillView;

    impl PillView {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            fire(PillClick::Primary);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _event: &NSEvent) {
            fire(PillClick::Secondary);
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            fire(PillClick::Accessibility);
            true
        }
    }
);

impl PillView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: designated initialiser of NSView.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
}

struct Pill {
    panel: Retained<NSPanel>,
    view: Retained<PillView>,
    label: Retained<NSTextField>,
    dot: Retained<NSView>,
    meter: Retained<NSView>,
}

const PILL_HEIGHT: f64 = 32.0;
const PAD: f64 = 14.0;
const DOT: f64 = 8.0;
const METER_W: f64 = 36.0;
const BOTTOM_MARGIN: f64 = 28.0;

fn make_layer_view(mtm: MainThreadMarker, color: &NSColor, radius: f64) -> Retained<NSView> {
    let v = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
    v.setWantsLayer(true);
    if let Some(layer) = v.layer() {
        layer.setBackgroundColor(Some(&color.CGColor()));
        layer.setCornerRadius(radius);
    }
    v
}

fn create_pill(mtm: MainThreadMarker) -> Pill {
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(160.0, PILL_HEIGHT));
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        rect,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setFloatingPanel(true);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setHidesOnDeactivate(false);
    panel.setOpaque(false);
    panel.setHasShadow(true);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setLevel(25); // status-window level: above normal and floating windows
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    // SAFETY: the panel is retained by `Pill` for the whole session.
    unsafe { panel.setReleasedWhenClosed(false) };

    let view = PillView::new(mtm, rect);
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        let bg = NSColor::colorWithSRGBRed_green_blue_alpha(0.118, 0.106, 0.090, 0.94);
        layer.setBackgroundColor(Some(&bg.CGColor()));
        layer.setCornerRadius(PILL_HEIGHT / 2.0);
    }
    view.setAccessibilityElement(true);
    // SAFETY: reading an immutable framework constant.
    view.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));

    let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    label.setTextColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
        0.93, 0.91, 0.87, 1.0,
    )));
    // SAFETY: reading an immutable framework constant.
    label.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, unsafe {
        NSFontWeightMedium
    })));
    label.setAccessibilityElement(false);

    let dot = make_layer_view(mtm, &NSColor::systemRedColor(), DOT / 2.0);
    let meter = make_layer_view(
        mtm,
        &NSColor::colorWithSRGBRed_green_blue_alpha(0.85, 0.47, 0.31, 1.0),
        2.0,
    );
    view.addSubview(&dot);
    view.addSubview(&meter);
    view.addSubview(&label);
    panel.setContentView(Some(&view));
    Pill {
        panel,
        view,
        label,
        dot,
        meter,
    }
}

fn layout(pill: &Pill, mtm: MainThreadMarker, content: &PillContent) {
    let (text, show_dot, level, ax_label, ax_hint) = match content {
        PillContent::Hidden => {
            pill.panel.orderOut(None);
            return;
        }
        PillContent::Recording { level, label } => {
            (label.as_str(), true, Some(*level), label, None)
        }
        PillContent::Text { label } => (label.as_str(), false, None, label, None),
        PillContent::Meeting { label, hint } => (label.as_str(), true, None, label, Some(hint)),
    };
    pill.label.setStringValue(&NSString::from_str(text));
    let text_size = pill.label.fittingSize();
    let mut x = PAD;
    let mid = PILL_HEIGHT / 2.0;
    pill.dot.setHidden(!show_dot);
    if show_dot {
        pill.dot.setFrame(NSRect::new(
            NSPoint::new(x, mid - DOT / 2.0),
            NSSize::new(DOT, DOT),
        ));
        x += DOT + 8.0;
    }
    match level {
        Some(level) => {
            let w = (METER_W * f64::from(level.clamp(0.0, 1.0))).max(3.0);
            pill.meter.setHidden(false);
            pill.meter
                .setFrame(NSRect::new(NSPoint::new(x, mid - 2.0), NSSize::new(w, 4.0)));
            x += METER_W + 10.0;
        }
        None => pill.meter.setHidden(true),
    }
    pill.label.setFrame(NSRect::new(
        NSPoint::new(x, mid - text_size.height / 2.0),
        NSSize::new(text_size.width, text_size.height),
    ));
    let width = (x + text_size.width + PAD).max(PILL_HEIGHT * 2.0);

    pill.view
        .setAccessibilityLabel(Some(&NSString::from_str(ax_label)));
    pill.view
        .setAccessibilityHelp(ax_hint.map(|h| NSString::from_str(h)).as_deref());

    let screen = NSScreen::mainScreen(mtm).map(|s| s.visibleFrame());
    let origin = screen.map_or(NSPoint::new(0.0, 0.0), |vf| {
        NSPoint::new(
            vf.origin.x + (vf.size.width - width) / 2.0,
            vf.origin.y + BOTTOM_MARGIN,
        )
    });
    pill.panel
        .setFrame_display(NSRect::new(origin, NSSize::new(width, PILL_HEIGHT)), true);
    pill.panel.orderFrontRegardless();
}

/// Creates the pill (hidden). `on_click` runs on the main thread.
pub fn pill_install(on_click: impl Fn(PillClick) + Send + Sync + 'static) {
    let _ = PILL_CALLBACK.set(Box::new(on_click));
    on_main_later(|mtm| {
        let pill = create_pill(mtm);
        PILL.with(|p| *p.borrow_mut() = Some(pill));
    });
}

/// Updates what the pill shows (callable from any thread).
pub fn pill_set(content: PillContent) {
    on_main(move |mtm| {
        PILL.with(|p| {
            if let Some(pill) = p.borrow().as_ref() {
                layout(pill, mtm, &content);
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
