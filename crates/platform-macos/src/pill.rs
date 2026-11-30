//! The recording pill: a small dark capsule at the bottom of the screen, drawn natively in a
//! non-activating panel (so pasting still targets the user's app) and animated at 60 fps.
//!
//! States: resting (a tiny bar that grows on hover and shows the shortcut), recording (cancel
//! button, an 11-bar waveform that follows the voice and "breathes" during silence, confirm
//! button), transcribing (three bouncing dots), done (a check mark drawn in), messages (with a
//! small shake when nothing was heard) and meeting (a discreet little waveform, no text and no
//! red dot, so it does not draw attention when the screen is shared; the timer shows on hover).

use std::cell::RefCell;
use std::f64::consts::PI;
use std::ptr::NonNull;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSBackingStoreType, NSBezierPath, NSColor, NSEvent,
    NSFont, NSFontAttributeName, NSFontWeightMedium, NSForegroundColorAttributeName,
    NSLineCapStyle, NSLineJoinStyle, NSPanel, NSScreen, NSStringDrawing, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWindowStyleMask,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString, NSTimer};

use crate::shell::on_main;

/// What the pill shows (set by the app, any thread).
#[derive(Debug, Clone, PartialEq)]
pub enum PillState {
    Hidden,
    /// Nothing is happening; `hint` appears on hover (e.g. "Hold ⌥ Space to dictate").
    Resting {
        hint: String,
    },
    /// Dictation: `level` is the live input level, 0–1; `preview` the words recognised so
    /// far (empty when the live preview is off or nothing is recognised yet).
    Recording {
        level: f32,
        preview: String,
    },
    Transcribing,
    /// The text was pasted.
    Done,
    /// A short message; `shake` for "nothing heard", `error` adds a red dot.
    Message {
        text: String,
        error: bool,
        shake: bool,
    },
    /// A call seems to have started: `text` ("Zoom call detected"), `action` (the label of the
    /// record button), with a ✕ to dismiss.
    Suggest {
        text: String,
        action: String,
    },
    /// A meeting is recording: `level` is the live meeting audio level (0–1), `label` (the
    /// timer) appears on hover only, `hint` is the VoiceOver description of a click.
    Meeting {
        label: String,
        hint: String,
        level: f32,
    },
}

/// Where the pill was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillClick {
    /// The capsule itself (resting: start dictating; meeting: show the meeting panel).
    Body,
    /// The ✕ button while recording or transcribing.
    Cancel,
    /// The ✓ button while recording.
    Confirm,
    /// Hover toolbar of the resting pill: start a meeting.
    StartMeeting,
    /// Hover toolbar of the resting pill: show the VoiceCraft window.
    OpenApp,
}

// ---------------------------------------------------------------------------------------------
// Geometry and colours (points)

const BARS: usize = 11;
const BAR_W: f64 = 2.5;
const BAR_GAP: f64 = 2.0;
const BAR_MIN: f64 = 3.0;
const BAR_MAX: f64 = 18.0;
const BUTTON: f64 = 24.0;
const PAD: f64 = 6.0;
const INNER_GAP: f64 = 10.0;
const REC_H: f64 = 36.0;
const RESTING_BAR: (f64, f64) = (38.0, 6.0);
const RESTING_ZONE: (f64, f64) = (110.0, 26.0);
const HOVER_H: f64 = 34.0;
/// Hover toolbar buttons (dictate, meeting, open) of the resting pill.
const TOOL_BTN: f64 = 26.0;
const TOOL_GAP: f64 = 4.0;
const TOOL_TEXT_X: f64 = 14.0;
/// Distance from the bottom of the usable screen area (above the Dock when it is shown).
const BOTTOM_MARGIN: f64 = 26.0;
const FRAME: f64 = 1.0 / 60.0;
/// Waveform scroll step.
const SHIFT_SECS: f64 = 0.045;
/// Input level under which the user is considered silent.
const QUIET_LEVEL: f32 = 0.06;
/// Silence duration before the breathing animation starts.
const QUIET_SECS: f64 = 0.5;
/// Meeting pill: a few small bars in a compact capsule.
const MEET_BARS: usize = 7;
const MEET_BAR_W: f64 = 2.0;
const MEET_GAP: f64 = 2.0;
const MEET_MIN: f64 = 2.0;
const MEET_MAX: f64 = 10.0;
const MEET_PAD: f64 = 11.0;
const MEET_H: f64 = 22.0;
/// Live preview line above the dictation controls.
const PREVIEW_H: f64 = 24.0;
const PREVIEW_PAD: f64 = 16.0;
const PREVIEW_MAX_TEXT: f64 = 380.0;
const PREVIEW_SIZE: f64 = 12.5;

fn rgba(r: u8, g: u8, b: u8, a: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
        a,
    )
}
fn capsule_fill() -> Retained<NSColor> {
    rgba(0x18, 0x16, 0x1D, 0.96)
}
fn capsule_line() -> Retained<NSColor> {
    rgba(0xFF, 0xFF, 0xFF, 0.14)
}
fn cream(a: f64) -> Retained<NSColor> {
    rgba(0xFF, 0xFC, 0xEE, a)
}
fn violet() -> Retained<NSColor> {
    rgba(0xA9, 0x8B, 0xFF, 1.0)
}
fn coral(a: f64) -> Retained<NSColor> {
    rgba(0xFF, 0x73, 0x50, a)
}
fn button_grey() -> Retained<NSColor> {
    rgba(0x3A, 0x36, 0x42, 1.0)
}
fn ink() -> Retained<NSColor> {
    rgba(0x14, 0x12, 0x18, 1.0)
}

// ---------------------------------------------------------------------------------------------
// Model (main thread only)

struct Model {
    state: PillState,
    since: Instant,
    hovered: bool,
    size: (f64, f64),
    level: f32,
    smoothed: f32,
    levels: [f32; BARS],
    last_shift: Instant,
    quiet_since: Option<Instant>,
    silent_mix: f64,
    /// Live preview: raw text, the part that fits (with a leading "…"), and its width.
    preview_raw: String,
    preview_shown: String,
    preview_width: f64,
}

impl Model {
    fn new() -> Self {
        Self {
            state: PillState::Hidden,
            since: Instant::now(),
            hovered: false,
            size: (0.0, 0.0),
            level: 0.0,
            smoothed: 0.0,
            levels: [0.0; BARS],
            last_shift: Instant::now(),
            quiet_since: None,
            silent_mix: 0.0,
            preview_raw: String::new(),
            preview_shown: String::new(),
            preview_width: 0.0,
        }
    }

    /// Keeps the end of the preview that fits on one line.
    fn update_preview(&mut self, raw: &str) {
        if raw == self.preview_raw {
            return;
        }
        self.preview_raw = raw.to_owned();
        let words: Vec<&str> = raw.split_whitespace().collect();
        let mut start = 0;
        loop {
            let tail = words[start..].join(" ");
            let shown = if start > 0 {
                format!("…{tail}")
            } else {
                tail
            };
            let width = Self::text_size(&shown, PREVIEW_SIZE).width;
            if width <= PREVIEW_MAX_TEXT || start + 1 >= words.len() {
                self.preview_shown = shown;
                self.preview_width = width.min(PREVIEW_MAX_TEXT);
                return;
            }
            start += 1;
        }
    }

    fn age(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }

    fn text_size(text: &str, size: f64) -> NSSize {
        let attrs = text_attrs(size, &cream(1.0));
        // SAFETY: attribute dictionary with the documented key types.
        unsafe { NSString::from_str(text).sizeWithAttributes(Some(&attrs)) }
    }

    /// Size the panel should have for the current state.
    fn target_size(&self) -> (f64, f64) {
        match &self.state {
            PillState::Hidden => (0.0, 0.0),
            PillState::Resting { hint } => {
                if self.hovered && !hint.is_empty() {
                    let t = Self::text_size(hint, 12.5);
                    (
                        tool_x(t.width) + 3.0 * TOOL_BTN + 2.0 * TOOL_GAP + 5.0,
                        HOVER_H,
                    )
                } else {
                    RESTING_ZONE
                }
            }
            PillState::Recording { .. } if !self.preview_shown.is_empty() => (
                rec_width().max(self.preview_width + 2.0 * PREVIEW_PAD),
                REC_H + PREVIEW_H,
            ),
            PillState::Recording { .. } | PillState::Transcribing => (rec_width(), REC_H),
            PillState::Done => (REC_H + 12.0, REC_H),
            PillState::Message { text, error, .. } => {
                let t = Self::text_size(text, 12.5);
                (t.width + 30.0 + if *error { 14.0 } else { 0.0 }, 32.0)
            }
            PillState::Suggest { text, action } => {
                let t = Self::text_size(text, 12.5);
                (
                    suggest_layout(t.width, Self::text_size(action, 12.5).width).total,
                    REC_H,
                )
            }
            PillState::Meeting { label, .. } => {
                let bars = meet_bars_width() + 2.0 * MEET_PAD;
                if self.hovered && !label.is_empty() {
                    let t = Self::text_size(label, 11.5);
                    (bars + t.width + 4.0, MEET_H + 4.0)
                } else {
                    (bars, MEET_H)
                }
            }
        }
    }

    /// Live audio level of the current state, for the waveform.
    fn live_level(&self) -> Option<f32> {
        match self.state {
            PillState::Recording { level, .. } | PillState::Meeting { level, .. } => Some(level),
            _ => None,
        }
    }

    /// Advances animations by one frame. Returns true while something moves.
    fn step(&mut self) -> bool {
        let mut moving = false;
        let target = self.target_size();
        let (w, h) = self.size;
        let nw = w + (target.0 - w) * 0.28;
        let nh = h + (target.1 - h) * 0.28;
        if (nw - target.0).abs() < 0.3 && (nh - target.1).abs() < 0.3 {
            self.size = target;
        } else {
            self.size = (nw, nh);
            moving = true;
        }
        if self.live_level().is_some() {
            self.smoothed = self.smoothed * 0.35 + self.level * 0.65;
            if self.last_shift.elapsed().as_secs_f64() >= SHIFT_SECS {
                self.levels.rotate_left(1);
                self.levels[BARS - 1] = self.smoothed;
                self.last_shift = Instant::now();
            }
            if self.level < QUIET_LEVEL {
                let since = *self.quiet_since.get_or_insert_with(Instant::now);
                let target_mix = if since.elapsed().as_secs_f64() > QUIET_SECS {
                    1.0
                } else {
                    0.0
                };
                self.silent_mix += (target_mix - self.silent_mix) * 0.08;
            } else {
                self.quiet_since = None;
                self.silent_mix += (0.0 - self.silent_mix) * 0.2;
            }
            moving = true;
        }
        moving
            || matches!(
                self.state,
                PillState::Transcribing | PillState::Meeting { .. }
            )
            || (matches!(self.state, PillState::Done | PillState::Message { .. })
                && self.age() < 0.8)
    }
}

/// Horizontal layout of the call suggestion: ✕, text, record chip.
struct SuggestLayout {
    text_x: f64,
    chip_x: f64,
    chip_w: f64,
    total: f64,
}

fn suggest_layout(text_w: f64, action_w: f64) -> SuggestLayout {
    let text_x = PAD + BUTTON + INNER_GAP;
    let chip_w = action_w + 24.0;
    let chip_x = text_x + text_w + INNER_GAP;
    SuggestLayout {
        text_x,
        chip_x,
        chip_w,
        total: chip_x + chip_w + PAD,
    }
}

/// Left edge of the toolbar buttons, after the hint text.
fn tool_x(text_w: f64) -> f64 {
    TOOL_TEXT_X + text_w + 10.0
}

/// Which toolbar button (0 dictate, 1 meeting, 2 open) is under `x`, if any.
fn tool_at(text_w: f64, x: f64) -> Option<usize> {
    let start = tool_x(text_w);
    (0..3).find(|i| {
        let left = start + *i as f64 * (TOOL_BTN + TOOL_GAP);
        x >= left - 2.0 && x <= left + TOOL_BTN + 2.0
    })
}

fn meet_bars_width() -> f64 {
    MEET_BARS as f64 * MEET_BAR_W + (MEET_BARS as f64 - 1.0) * MEET_GAP
}

fn rec_width() -> f64 {
    let bars = BARS as f64 * BAR_W + (BARS as f64 - 1.0) * BAR_GAP;
    2.0 * PAD + 2.0 * BUTTON + 2.0 * INNER_GAP + bars
}

fn text_attrs(size: f64, color: &NSColor) -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: reading immutable framework constants.
    let (font_key, color_key, weight) = unsafe {
        (
            NSFontAttributeName,
            NSForegroundColorAttributeName,
            NSFontWeightMedium,
        )
    };
    let font = NSFont::systemFontOfSize_weight(size, weight);
    // SAFETY: NSFont and NSColor are NSObjects; the dictionary only stores them.
    let values: [Retained<AnyObject>; 2] = unsafe {
        [
            Retained::cast_unchecked(font),
            Retained::cast_unchecked(color.retain()),
        ]
    };
    NSDictionary::from_retained_objects(&[font_key, color_key], &values)
}

// ---------------------------------------------------------------------------------------------
// View

type ClickCallback = Box<dyn Fn(PillClick) + Send + Sync>;
static CLICK: OnceLock<ClickCallback> = OnceLock::new();

thread_local! {
    static MODEL: RefCell<Model> = RefCell::new(Model::new());
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

struct Ui {
    panel: Retained<NSPanel>,
    view: Retained<PillView>,
    timer: Option<Retained<NSTimer>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "VCPillView"]
    struct PillView;

    impl PillView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            MODEL.with(|m| draw(&m.borrow(), self.bounds()));
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let p = self.convertPoint_fromView(event.locationInWindow(), None);
            let click = MODEL.with(|m| hit(&m.borrow(), p, self.bounds()));
            if let Some(cb) = CLICK.get() {
                cb(click);
            }
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _event: &NSEvent) {
            if let Some(cb) = CLICK.get() {
                cb(PillClick::Body);
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            MODEL.with(|m| m.borrow_mut().hovered = true);
            ensure_timer();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            MODEL.with(|m| m.borrow_mut().hovered = false);
            ensure_timer();
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> Bool {
            if let Some(cb) = CLICK.get() {
                cb(PillClick::Body);
            }
            Bool::YES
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

fn hit(m: &Model, p: NSPoint, bounds: NSRect) -> PillClick {
    match &m.state {
        PillState::Recording { .. } | PillState::Transcribing => {
            let w = bounds.size.width;
            if p.x < PAD + BUTTON + 4.0 {
                PillClick::Cancel
            } else if p.x > w - PAD - BUTTON - 4.0 && matches!(m.state, PillState::Recording { .. })
            {
                PillClick::Confirm
            } else {
                PillClick::Body
            }
        }
        PillState::Resting { hint } if m.hovered && !hint.is_empty() => {
            match tool_at(Model::text_size(hint, 12.5).width, p.x) {
                Some(1) => PillClick::StartMeeting,
                Some(2) => PillClick::OpenApp,
                _ => PillClick::Body,
            }
        }
        PillState::Suggest { .. } => {
            if p.x < PAD + BUTTON + 4.0 {
                PillClick::Cancel
            } else {
                PillClick::Confirm
            }
        }
        _ => PillClick::Body,
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing

fn capsule(rect: NSRect) {
    let r = rect.size.height / 2.0;
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r);
    capsule_fill().setFill();
    path.fill();
    capsule_line().setStroke();
    path.setLineWidth(1.0);
    path.stroke();
}

fn circle(center: NSPoint, d: f64, color: &NSColor) {
    let rect = NSRect::new(
        NSPoint::new(center.x - d / 2.0, center.y - d / 2.0),
        NSSize::new(d, d),
    );
    color.setFill();
    NSBezierPath::bezierPathWithOvalInRect(rect).fill();
}

fn stroke_lines(points: &[(NSPoint, NSPoint)], width: f64, color: &NSColor) {
    let path = NSBezierPath::bezierPath();
    for (a, b) in points {
        path.moveToPoint(*a);
        path.lineToPoint(*b);
    }
    path.setLineWidth(width);
    path.setLineCapStyle(NSLineCapStyle::Round);
    color.setStroke();
    path.stroke();
}

fn cross(center: NSPoint) {
    let s = 3.6;
    stroke_lines(
        &[
            (
                NSPoint::new(center.x - s, center.y - s),
                NSPoint::new(center.x + s, center.y + s),
            ),
            (
                NSPoint::new(center.x + s, center.y - s),
                NSPoint::new(center.x - s, center.y + s),
            ),
        ],
        1.7,
        &cream(1.0),
    );
}

/// Microphone: a capsule, a cradle and a stem.
fn mic_glyph(c: NSPoint) {
    let body = NSRect::new(NSPoint::new(c.x - 2.6, c.y - 6.0), NSSize::new(5.2, 8.0));
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(body, 2.6, 2.6);
    path.setLineWidth(1.5);
    cream(1.0).setStroke();
    path.stroke();
    let cradle = NSBezierPath::bezierPath();
    cradle.moveToPoint(NSPoint::new(c.x - 4.6, c.y - 0.5));
    cradle.curveToPoint_controlPoint1_controlPoint2(
        NSPoint::new(c.x + 4.6, c.y - 0.5),
        NSPoint::new(c.x - 4.6, c.y + 5.2),
        NSPoint::new(c.x + 4.6, c.y + 5.2),
    );
    cradle.setLineWidth(1.5);
    cradle.setLineCapStyle(NSLineCapStyle::Round);
    cradle.stroke();
    stroke_lines(
        &[(NSPoint::new(c.x, c.y + 3.8), NSPoint::new(c.x, c.y + 6.2))],
        1.5,
        &cream(1.0),
    );
}

/// Record: a ring with a coral dot.
fn record_glyph(c: NSPoint) {
    let ring = NSBezierPath::bezierPathWithOvalInRect(NSRect::new(
        NSPoint::new(c.x - 6.0, c.y - 6.0),
        NSSize::new(12.0, 12.0),
    ));
    ring.setLineWidth(1.5);
    cream(1.0).setStroke();
    ring.stroke();
    circle(c, 5.0, &coral(1.0));
}

/// Open the app: a small window with a title bar.
fn window_glyph(c: NSPoint) {
    let frame = NSRect::new(NSPoint::new(c.x - 6.5, c.y - 5.0), NSSize::new(13.0, 10.0));
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(frame, 2.2, 2.2);
    path.setLineWidth(1.5);
    cream(1.0).setStroke();
    path.stroke();
    stroke_lines(
        &[(
            NSPoint::new(c.x - 6.0, c.y - 2.2),
            NSPoint::new(c.x + 6.0, c.y - 2.2),
        )],
        1.4,
        &cream(1.0),
    );
}

/// Check mark drawn up to `progress` (0–1).
fn check(center: NSPoint, scale: f64, progress: f64, color: &NSColor) {
    let a = NSPoint::new(center.x - 4.6 * scale, center.y + 0.2 * scale);
    let b = NSPoint::new(center.x - 1.4 * scale, center.y + 3.4 * scale);
    let c = NSPoint::new(center.x + 5.0 * scale, center.y - 3.6 * scale);
    let first = (progress / 0.4).min(1.0);
    let second = ((progress - 0.4) / 0.6).clamp(0.0, 1.0);
    let path = NSBezierPath::bezierPath();
    path.moveToPoint(a);
    path.lineToPoint(NSPoint::new(
        a.x + (b.x - a.x) * first,
        a.y + (b.y - a.y) * first,
    ));
    if second > 0.0 {
        path.lineToPoint(NSPoint::new(
            b.x + (c.x - b.x) * second,
            b.y + (c.y - b.y) * second,
        ));
    }
    path.setLineWidth(2.0 * scale.max(1.0));
    path.setLineCapStyle(NSLineCapStyle::Round);
    path.setLineJoinStyle(NSLineJoinStyle::Round);
    color.setStroke();
    path.stroke();
}

fn text_centered(text: &str, center: NSPoint, size: f64, color: &NSColor) {
    let attrs = text_attrs(size, color);
    let s = NSString::from_str(text);
    // SAFETY: attribute dictionary with the documented key types.
    unsafe {
        let t = s.sizeWithAttributes(Some(&attrs));
        s.drawAtPoint_withAttributes(
            NSPoint::new(center.x - t.width / 2.0, center.y - t.height / 2.0),
            Some(&attrs),
        );
    }
}

fn draw(m: &Model, bounds: NSRect) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    if w < 1.0 || h < 1.0 {
        return;
    }
    let mid = NSPoint::new(w / 2.0, h / 2.0);
    let t = m.age();
    match &m.state {
        PillState::Hidden => {}
        PillState::Resting { hint } => {
            // Almost invisible fill keeps the hover zone clickable.
            rgba(0, 0, 0, 0.01).setFill();
            NSBezierPath::bezierPathWithRect(bounds).fill();
            let expanded = w > RESTING_ZONE.0 + 4.0 || (m.hovered && !hint.is_empty());
            if expanded {
                capsule(NSRect::new(
                    NSPoint::new(0.5, 0.5),
                    NSSize::new(w - 1.0, h - 1.0),
                ));
                if (w - m.target_size().0).abs() < 8.0 {
                    let text_w = Model::text_size(hint, 12.5).width;
                    text_centered(
                        hint,
                        NSPoint::new(TOOL_TEXT_X + text_w / 2.0, mid.y),
                        12.5,
                        &cream(0.85),
                    );
                    let start = tool_x(text_w);
                    for i in 0..3 {
                        let c = NSPoint::new(
                            start + i as f64 * (TOOL_BTN + TOOL_GAP) + TOOL_BTN / 2.0,
                            mid.y,
                        );
                        circle(c, TOOL_BTN, &button_grey());
                        match i {
                            0 => mic_glyph(c),
                            1 => record_glyph(c),
                            _ => window_glyph(c),
                        }
                    }
                }
            } else {
                let (bw, bh) = RESTING_BAR;
                let rect = NSRect::new(
                    NSPoint::new(mid.x - bw / 2.0, mid.y - bh / 2.0),
                    NSSize::new(bw, bh),
                );
                let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    rect,
                    bh / 2.0,
                    bh / 2.0,
                );
                rgba(0x18, 0x16, 0x1D, 0.62).setFill();
                path.fill();
                rgba(0xFF, 0xFF, 0xFF, 0.30).setStroke();
                path.setLineWidth(1.0);
                path.stroke();
            }
        }
        PillState::Recording { .. } | PillState::Transcribing => {
            capsule(NSRect::new(
                NSPoint::new(0.5, 0.5),
                NSSize::new(w - 1.0, h - 1.0),
            ));
            // With a live preview the controls sit on the bottom row, the words above.
            let has_preview = h > REC_H + PREVIEW_H / 2.0;
            let mid = if has_preview {
                NSPoint::new(w / 2.0, h - REC_H / 2.0)
            } else {
                mid
            };
            if has_preview && !m.preview_shown.is_empty() && (h - m.target_size().1).abs() < 4.0 {
                text_centered(
                    &m.preview_shown,
                    NSPoint::new(w / 2.0, PREVIEW_H / 2.0 + 6.0),
                    PREVIEW_SIZE,
                    &cream(0.92),
                );
            }
            let left = NSPoint::new(PAD + BUTTON / 2.0, mid.y);
            circle(left, BUTTON, &button_grey());
            cross(left);
            if matches!(m.state, PillState::Recording { .. }) {
                let right = NSPoint::new(w - PAD - BUTTON / 2.0, mid.y);
                circle(right, BUTTON, &violet());
                check(right, 1.0, 1.0, &ink());
                draw_bars(m, mid, t);
            } else {
                // Three dots bouncing in turn.
                for k in 0..3 {
                    let phase = t * 2.0 * PI / 0.9 - k as f64 * 0.7;
                    let lift = (phase.sin().max(0.0)) * 5.0;
                    let area_mid = (PAD + BUTTON + INNER_GAP + w - PAD) / 2.0;
                    let x = area_mid + (k as f64 - 1.0) * 10.0;
                    circle(NSPoint::new(x, mid.y - lift), 5.0, &cream(0.9));
                }
            }
        }
        PillState::Done => {
            capsule(NSRect::new(
                NSPoint::new(0.5, 0.5),
                NSSize::new(w - 1.0, h - 1.0),
            ));
            circle(mid, BUTTON, &violet());
            check(mid, 1.0, (t / 0.3).min(1.0), &ink());
        }
        PillState::Message { text, error, shake } => {
            let dx = if *shake && t < 0.7 {
                5.0 * (t * 2.0 * PI * 7.0).sin() * (-t * 5.0).exp()
            } else {
                0.0
            };
            capsule(NSRect::new(
                NSPoint::new(0.5, 0.5),
                NSSize::new(w - 1.0, h - 1.0),
            ));
            let mut center = NSPoint::new(mid.x + dx, mid.y);
            if *error {
                circle(NSPoint::new(15.0 + dx, mid.y), 7.0, &coral(1.0));
                center.x += 7.0;
            }
            text_centered(text, center, 12.5, &cream(1.0));
        }
        PillState::Suggest { text, action } => {
            capsule(NSRect::new(
                NSPoint::new(0.5, 0.5),
                NSSize::new(w - 1.0, h - 1.0),
            ));
            let left = NSPoint::new(PAD + BUTTON / 2.0, mid.y);
            circle(left, BUTTON, &button_grey());
            cross(left);
            let text_w = Model::text_size(text, 12.5).width;
            let action_w = Model::text_size(action, 12.5).width;
            let l = suggest_layout(text_w, action_w);
            if (w - l.total).abs() < 6.0 {
                text_centered(
                    text,
                    NSPoint::new(l.text_x + text_w / 2.0, mid.y),
                    12.5,
                    &cream(1.0),
                );
                let chip = NSRect::new(
                    NSPoint::new(l.chip_x, mid.y - BUTTON / 2.0),
                    NSSize::new(l.chip_w, BUTTON),
                );
                violet().setFill();
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    chip,
                    BUTTON / 2.0,
                    BUTTON / 2.0,
                )
                .fill();
                text_centered(
                    action,
                    NSPoint::new(l.chip_x + l.chip_w / 2.0, mid.y),
                    12.5,
                    &ink(),
                );
            }
        }
        PillState::Meeting { label, .. } => {
            capsule(NSRect::new(
                NSPoint::new(0.5, 0.5),
                NSSize::new(w - 1.0, h - 1.0),
            ));
            let bars_w = meet_bars_width();
            let bars_mid = NSPoint::new(MEET_PAD + bars_w / 2.0, mid.y);
            let levels = &m.levels[BARS - MEET_BARS..];
            draw_wave(
                m,
                levels,
                bars_mid,
                t,
                Wave {
                    bar_w: MEET_BAR_W,
                    gap: MEET_GAP,
                    min: MEET_MIN,
                    max: MEET_MAX,
                    alpha: 0.82,
                },
            );
            let full = m.target_size().0;
            if m.hovered && (w - full).abs() < 6.0 {
                let attrs = text_attrs(11.5, &cream(0.9));
                let s = NSString::from_str(label);
                // SAFETY: attribute dictionary with the documented key types.
                unsafe {
                    let ts = s.sizeWithAttributes(Some(&attrs));
                    s.drawAtPoint_withAttributes(
                        NSPoint::new(MEET_PAD + bars_w + 6.0, mid.y - ts.height / 2.0),
                        Some(&attrs),
                    );
                }
            }
        }
    }
}

/// Dictation waveform.
fn draw_bars(m: &Model, mid: NSPoint, t: f64) {
    draw_wave(
        m,
        &m.levels,
        mid,
        t,
        Wave {
            bar_w: BAR_W,
            gap: BAR_GAP,
            min: BAR_MIN,
            max: BAR_MAX,
            alpha: 1.0,
        },
    );
}

/// Bar geometry of a waveform.
struct Wave {
    bar_w: f64,
    gap: f64,
    min: f64,
    max: f64,
    alpha: f64,
}

/// Waveform: bars follow the recent input level (newest on the right); during silence they
/// fade into a soft travelling wave, like breathing.
fn draw_wave(m: &Model, levels: &[f32], mid: NSPoint, t: f64, g: Wave) {
    let n = levels.len() as f64;
    let total = n * g.bar_w + (n - 1.0) * g.gap;
    let x0 = mid.x - total / 2.0;
    let centre = ((n - 1.0) / 2.0).max(1.0);
    let breath = (g.max - g.min) * 0.33;
    for (i, level) in levels.iter().enumerate() {
        let fi = i as f64;
        let taper = 1.0 - 0.45 * ((fi - centre).abs() / centre);
        let audio = g.min + (g.max - g.min) * f64::from(level.clamp(0.0, 1.0)) * taper;
        let wave = g.min + breath * (0.5 + 0.5 * (t * 2.0 * PI / 1.4 - fi * 0.6).sin());
        let hgt = audio + (wave - audio) * m.silent_mix;
        let alpha = g.alpha * (1.0 - 0.35 * m.silent_mix);
        let rect = NSRect::new(
            NSPoint::new(x0 + fi * (g.bar_w + g.gap), mid.y - hgt / 2.0),
            NSSize::new(g.bar_w, hgt),
        );
        cream(alpha).setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, g.bar_w / 2.0, g.bar_w / 2.0)
            .fill();
    }
}

// ---------------------------------------------------------------------------------------------
// Panel and frame loop

/// Where the pill sits along the bottom of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillAnchor {
    Left,
    Center,
    Right,
}

/// Current anchor (0 = left, 1 = centre, 2 = right).
static ANCHOR: AtomicU8 = AtomicU8::new(1);
/// Distance from the screen side when the pill sits on the left or the right.
const SIDE_MARGIN: f64 = 28.0;

/// Moves the pill to the left, the centre or the right of the bottom of the screen.
pub fn set_anchor(anchor: PillAnchor) {
    let value = match anchor {
        PillAnchor::Left => 0,
        PillAnchor::Center => 1,
        PillAnchor::Right => 2,
    };
    if ANCHOR.swap(value, Ordering::Relaxed) != value {
        // One frame puts the panel at its new place.
        on_main(|_| ensure_timer());
    }
}

/// X of a pill `width` wide in a screen area starting at `left` and `screen_width` wide.
fn anchored_x(anchor: u8, left: f64, screen_width: f64, width: f64) -> f64 {
    let x = match anchor {
        0 => left + SIDE_MARGIN,
        2 => left + screen_width - width - SIDE_MARGIN,
        _ => left + (screen_width - width) / 2.0,
    };
    x.round()
}

fn place(ui: &Ui, mtm: MainThreadMarker, size: (f64, f64)) {
    // Never ordered out: a window that comes back loses its place on the other desktops. Hidden
    // means fully transparent and click-through.
    let shown = size.0 >= 1.0 && size.1 >= 1.0;
    if !shown {
        if ui.panel.alphaValue() > 0.0 {
            ui.panel.setAlphaValue(0.0);
            ui.panel.setIgnoresMouseEvents(true);
        }
        return;
    }
    let anchor = ANCHOR.load(Ordering::Relaxed);
    let screen = NSScreen::mainScreen(mtm).map(|s| s.visibleFrame());
    let origin = screen.map_or(NSPoint::new(0.0, 0.0), |vf| {
        NSPoint::new(
            anchored_x(anchor, vf.origin.x, vf.size.width, size.0),
            vf.origin.y + BOTTOM_MARGIN,
        )
    });
    ui.panel.setFrame_display(
        NSRect::new(origin, NSSize::new(size.0.round(), size.1.round())),
        true,
    );
    if !ui.panel.isVisible() {
        ui.panel.orderFrontRegardless();
        crate::spaces::pin(&ui.panel);
    }
    if ui.panel.alphaValue() < 1.0 {
        ui.panel.setAlphaValue(1.0);
        ui.panel.setIgnoresMouseEvents(false);
        ui.panel.orderFrontRegardless();
        crate::spaces::repair(&ui.panel);
    }
}

fn tick(mtm: MainThreadMarker) {
    let (moving, size, shadow) = MODEL.with(|m| {
        let mut m = m.borrow_mut();
        let moving = m.step();
        // No window shadow around the invisible hover zone of the resting bar.
        let shadow =
            !matches!(m.state, PillState::Resting { .. }) || m.size.0 > RESTING_ZONE.0 + 4.0;
        (moving, m.size, shadow)
    });
    UI.with(|u| {
        if let Some(ui) = u.borrow_mut().as_mut() {
            if ui.panel.hasShadow() != shadow {
                ui.panel.setHasShadow(shadow);
            }
            place(ui, mtm, size);
            ui.view.setNeedsDisplay(true);
            if !moving && let Some(timer) = ui.timer.take() {
                timer.invalidate();
                ui.panel.invalidateShadow();
            }
        }
    });
}

/// Starts the 60 fps frame loop if it is not running.
fn ensure_timer() {
    UI.with(|u| {
        let mut u = u.borrow_mut();
        let Some(ui) = u.as_mut() else { return };
        if ui.timer.is_some() {
            return;
        }
        let block = RcBlock::new(|_t: NonNull<NSTimer>| {
            if let Some(mtm) = MainThreadMarker::new() {
                tick(mtm);
            }
        });
        // SAFETY: the block only runs on the main run loop (scheduled from the main thread).
        let timer =
            unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(FRAME, true, &block) };
        ui.timer = Some(timer);
    });
}

fn create(mtm: MainThreadMarker) -> Ui {
    let rect = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(RESTING_ZONE.0, RESTING_ZONE.1),
    );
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
    panel.setLevel(25);
    crate::spaces::keep_panel(&panel);
    // SAFETY: the panel is retained by `Ui` for the whole session.
    unsafe { panel.setReleasedWhenClosed(false) };
    let view = PillView::new(mtm, rect);
    view.setAccessibilityElement(true);
    // SAFETY: reading an immutable framework constant.
    view.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
    // SAFETY: tracking area owned by the view, with standard options.
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            rect,
            NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect,
            Some(&view),
            None,
        )
    };
    view.addTrackingArea(&area);
    panel.setContentView(Some(&view));
    Ui {
        panel,
        view,
        timer: None,
    }
}

/// Creates the pill once the event loop runs. `on_click` runs on the main thread.
pub fn install(on_click: impl Fn(PillClick) + Send + Sync + 'static) {
    let _ = CLICK.set(Box::new(on_click));
    crate::shell::on_main_later(|mtm| {
        let ui = create(mtm);
        UI.with(|u| *u.borrow_mut() = Some(ui));
        ensure_timer();
    });
}

fn accessibility_label(state: &PillState) -> Option<String> {
    match state {
        PillState::Hidden
        | PillState::Recording { .. }
        | PillState::Transcribing
        | PillState::Done => None,
        PillState::Resting { hint } => Some(hint.clone()),
        PillState::Message { text, .. } => Some(text.clone()),
        PillState::Suggest { text, .. } => Some(text.clone()),
        PillState::Meeting { label, .. } => Some(label.clone()),
    }
}

/// Updates the pill (callable from any thread).
pub fn set(state: PillState) {
    on_main(move |_| {
        let (changed_kind, label_changed) = MODEL.with(|m| {
            let mut m = m.borrow_mut();
            let same_kind = std::mem::discriminant(&m.state) == std::mem::discriminant(&state);
            let label_changed = accessibility_label(&m.state) != accessibility_label(&state);
            if !same_kind {
                m.since = Instant::now();
                m.levels = [0.0; BARS];
                m.smoothed = 0.0;
                m.silent_mix = 0.0;
                m.quiet_since = None;
            }
            m.state = state.clone();
            if let Some(level) = m.live_level() {
                m.level = level;
            }
            let preview = match &state {
                PillState::Recording { preview, .. } => preview.clone(),
                _ => String::new(),
            };
            m.update_preview(&preview);
            (!same_kind, label_changed)
        });
        UI.with(|u| {
            if let Some(ui) = u.borrow().as_ref()
                && (changed_kind || label_changed)
            {
                let label = accessibility_label(&state);
                ui.view
                    .setAccessibilityLabel(label.map(|l| NSString::from_str(&l)).as_deref());
                if let PillState::Meeting { hint, .. } = &state {
                    ui.view
                        .setAccessibilityHelp(Some(&NSString::from_str(hint)));
                } else {
                    ui.view.setAccessibilityHelp(None);
                }
            }
        });
        ensure_timer();
    });
}

/// Development helper: draws the pill in `state` (after `frames` animation frames fed with
/// `levels`, optionally hovered) into a PNG at 2×. Used by `examples/pill_preview.rs` to check
/// the drawing without screen-recording permission. Main thread only.
#[doc(hidden)]
pub fn preview_png(
    mtm: MainThreadMarker,
    state: PillState,
    hovered: bool,
    levels: &[f32],
    seconds_in_state: f64,
    path: &std::path::Path,
) -> bool {
    use objc2_app_kit::NSBitmapImageFileType;
    let size = MODEL.with(|m| {
        let mut m = m.borrow_mut();
        *m = Model::new();
        let preview = match &state {
            PillState::Recording { preview, .. } => preview.clone(),
            _ => String::new(),
        };
        m.state = state;
        m.update_preview(&preview);
        m.hovered = hovered;
        m.since = Instant::now() - std::time::Duration::from_secs_f64(seconds_in_state);
        m.size = m.target_size();
        for &l in levels {
            m.level = l;
            m.smoothed = l;
            m.levels.rotate_left(1);
            m.levels[BARS - 1] = l;
        }
        if levels.last().is_some_and(|l| *l < QUIET_LEVEL) {
            m.silent_mix = 1.0;
        }
        m.size
    });
    let rect = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(size.0.max(1.0), size.1.max(1.0)),
    );
    let view = PillView::new(mtm, rect);
    let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(rect) else {
        return false;
    };
    view.cacheDisplayInRect_toBitmapImageRep(rect, &rep);
    // SAFETY: plain PNG encoding of a bitmap we own.
    let data = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    };
    data.is_some_and(|d| std::fs::write(path, d.to_vec()).is_ok())
}

#[cfg(test)]
mod tests {
    use super::{SIDE_MARGIN, anchored_x};

    #[test]
    fn the_pill_sits_left_centre_or_right_of_the_screen_area() {
        // A 1000 pt wide area starting at x = 100, a pill 200 pt wide.
        assert_eq!(anchored_x(0, 100.0, 1000.0, 200.0), 100.0 + SIDE_MARGIN);
        assert_eq!(anchored_x(1, 100.0, 1000.0, 200.0), 500.0);
        assert_eq!(anchored_x(2, 100.0, 1000.0, 200.0), 900.0 - SIDE_MARGIN);
    }
}
