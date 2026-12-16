//! Reusable widgets. Colours and sizes come from `theme`.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Align2, Area, Color32, ComboBox, Context, CornerRadius, FontId, Frame, Id, Layout,
    Margin, Modal, Order, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    Widget, WidgetInfo, pos2, vec2,
};

use crate::theme::{self, CONTROL_HEIGHT, Tokens, radius, size, space};

pub fn muted(t: &Tokens, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(t.muted)
}

pub fn small_muted(t: &Tokens, text: impl Into<String>) -> RichText {
    muted(t, text).size(size::SMALL)
}

pub fn error_text(t: &Tokens, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(t.danger_text)
}

/// Body text limited to two rows, with an ellipsis when longer.
pub fn two_lines(text: &str, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::simple_format(
        text.to_owned(),
        TextFormat {
            font_id: FontId::new(size::BODY, egui::FontFamily::Proportional),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_rows = 2;
    job
}

// ---------------------------------------------------------------------------------------------
// Titles with an italic part
// ---------------------------------------------------------------------------------------------

/// Stands for the shortcut in a translated string: pass it as the `shortcut` argument, then
/// split the result with [`parse_marked`].
pub const SHORTCUT_MARK: &str = "\u{E000}";

/// A piece of a translated title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Italic(String),
    Shortcut,
}

/// Splits a translated string: `*…*` marks the italic part and [`SHORTCUT_MARK`] the place of
/// the shortcut. An unclosed `*` italicises the rest of the string.
pub fn parse_marked(text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut italic = false;
    let flush = |current: &mut String, italic: bool, pieces: &mut Vec<Piece>| {
        if !current.is_empty() {
            let text = std::mem::take(current);
            pieces.push(if italic {
                Piece::Italic(text)
            } else {
                Piece::Text(text)
            });
        }
    };
    for c in text.chars() {
        if c == '*' {
            flush(&mut current, italic, &mut pieces);
            italic = !italic;
        } else if c.to_string() == SHORTCUT_MARK {
            flush(&mut current, italic, &mut pieces);
            pieces.push(Piece::Shortcut);
        } else {
            current.push(c);
        }
    }
    flush(&mut current, italic, &mut pieces);
    pieces
}

/// The string without its markup (used as accessible name).
pub fn plain_text(text: &str) -> String {
    parse_marked(text)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(s) | Piece::Italic(s) => s,
            Piece::Shortcut => String::new(),
        })
        .collect()
}

/// Layout of a title: serif regular, with the `*…*` part in serif italic.
pub fn title_job(text: &str, font_size: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for piece in parse_marked(text) {
        let (content, family) = match piece {
            Piece::Text(s) => (s, theme::serif()),
            Piece::Italic(s) => (s, theme::serif_italic()),
            Piece::Shortcut => continue,
        };
        job.append(
            &content,
            0.0,
            TextFormat {
                font_id: FontId::new(font_size, family),
                color,
                ..Default::default()
            },
        );
    }
    job
}

pub fn page_title(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.add(egui::Label::new(title_job(text, size::PAGE_TITLE, t.ink)).wrap());
}

pub fn section_header(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.add_space(space::M);
    ui.add(egui::Label::new(title_job(text, size::SECTION, t.ink)).wrap());
}

/// Big line of the hero card: the text flows word by word, the italic part in serif italic and
/// the shortcut drawn as keycaps. `keys` are the key names of the shortcut.
pub fn hero_line(ui: &mut Ui, t: &Tokens, text: &str, keys: &[String]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(space::M, space::XS);
        for piece in parse_marked(text) {
            match piece {
                Piece::Text(s) => {
                    for word in s.split_whitespace() {
                        ui.label(
                            RichText::new(word)
                                .font(FontId::new(size::HERO, theme::serif()))
                                .color(t.ink),
                        );
                    }
                }
                Piece::Italic(s) => {
                    for word in s.split_whitespace() {
                        ui.label(
                            RichText::new(word)
                                .font(FontId::new(size::HERO, theme::serif_italic()))
                                .color(t.ink),
                        );
                    }
                }
                Piece::Shortcut => {
                    keycaps(ui, t, keys, KeycapSize::Large);
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Ink fill.
    Primary,
    /// Surface fill with an ink outline.
    Secondary,
    /// No border, hover fill only.
    Ghost,
    /// Coral fill.
    Danger,
    /// Outlined, for the ink floating bar.
    OnInk,
    /// Segment of a tab bar.
    Tab { selected: bool },
}

/// Pill-shaped button with a hover fade.
#[derive(Debug, Clone)]
pub struct PillButton {
    label: String,
    kind: ButtonKind,
    tokens: Tokens,
    small: bool,
    large: bool,
    icon: Option<crate::icons::Icon>,
    /// Takes exactly the available width; the icon is dropped when it does not fit.
    fill: bool,
}

impl PillButton {
    pub fn new(t: &Tokens, kind: ButtonKind, label: &str) -> Self {
        Self {
            label: label.to_owned(),
            kind,
            tokens: *t,
            small: matches!(kind, ButtonKind::Tab { .. }),
            large: false,
            icon: None,
            fill: false,
        }
    }

    /// Exactly as wide as the space it is given (narrow panels, equal columns).
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Draws a small icon before the label.
    pub fn icon(mut self, icon: crate::icons::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// 36 px instead of 40 px high.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// 48 px high, for the main action of a screen.
    pub fn large(mut self) -> Self {
        self.large = true;
        self.small = false;
        self
    }

    /// (fill, hover fill, text, stroke).
    fn colours(&self) -> (Color32, Color32, Color32, Stroke) {
        let t = &self.tokens;
        match self.kind {
            ButtonKind::Primary | ButtonKind::Tab { selected: true } => (
                t.ink,
                t.ink.lerp_to_gamma(t.violet, 0.35),
                t.on_ink,
                Stroke::NONE,
            ),
            ButtonKind::Secondary => (
                t.surface,
                t.hover_of(t.surface),
                t.ink,
                Stroke::new(theme::OUTLINE_WIDTH, t.ink),
            ),
            ButtonKind::Ghost | ButtonKind::Tab { selected: false } => {
                (Color32::TRANSPARENT, t.hover_fill(), t.ink, Stroke::NONE)
            }
            ButtonKind::Danger => (
                t.coral,
                t.coral.lerp_to_gamma(t.on_coral, 0.12),
                t.on_coral,
                Stroke::NONE,
            ),
            ButtonKind::OnInk => (
                Color32::TRANSPARENT,
                Tokens::faded(t.on_ink, 0.18),
                t.on_ink,
                Stroke::new(theme::BORDER_WIDTH, Tokens::faded(t.on_ink, 0.4)),
            ),
        }
    }
}

impl Widget for PillButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let (fill, hover, text_color, stroke) = self.colours();
        let height = if self.large {
            theme::LARGE_CONTROL_HEIGHT
        } else if self.small {
            theme::SMALL_CONTROL_HEIGHT
        } else {
            CONTROL_HEIGHT
        };
        let family = if matches!(self.kind, ButtonKind::Tab { selected: true }) {
            theme::bold()
        } else {
            theme::semibold()
        };
        let font = FontId::new(size::BODY, family);
        let galley = ui
            .painter()
            .layout_no_wrap(self.label.clone(), font, text_color);
        let icon_size = if self.small { 16.0 } else { 18.0 };
        let mut icon_room = if self.icon.is_some() {
            icon_size + space::S
        } else {
            0.0
        };
        let mut width = galley.size().x + icon_room + 2.0 * (space::M + 2.0);
        if self.fill {
            width = ui.available_width();
            if galley.size().x + icon_room + 2.0 * space::M > width {
                icon_room = 0.0;
            }
        } else if ui.layout().horizontal_justify() {
            width = width.max(ui.available_width());
        }
        let show_icon = icon_room > 0.0;
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &self.label));
        if ui.is_rect_visible(rect) {
            let anim = ui.ctx().animate_bool_with_time(
                response.id,
                response.hovered() || response.has_focus(),
                theme::HOVER_TIME,
            );
            let mut fill = fill.lerp_to_gamma(hover, anim);
            let mut text_color = text_color;
            let mut stroke = stroke;
            if !enabled {
                fill = Tokens::faded(fill, 0.4);
                text_color = Tokens::faded(text_color, 0.45);
                stroke.color = Tokens::faded(stroke.color, 0.45);
            }
            let round = CornerRadius::same(radius::PILL);
            let painter = ui.painter();
            painter.rect_filled(rect, round, fill);
            if stroke.width > 0.0 {
                painter.rect_stroke(rect, round, stroke, StrokeKind::Inside);
            }
            if response.has_focus() {
                painter.rect_stroke(
                    rect.expand(1.0),
                    round,
                    Stroke::new(theme::FOCUS_WIDTH, self.tokens.violet),
                    StrokeKind::Outside,
                );
            }
            let content = galley.size().x + icon_room;
            let left = rect.center().x - content / 2.0;
            if let Some(icon) = self.icon.filter(|_| show_icon) {
                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(left + icon_size / 2.0, rect.center().y),
                    vec2(icon_size, icon_size),
                );
                crate::icons::paint(painter, icon_rect, icon, text_color);
            }
            let pos = egui::pos2(left + icon_room, rect.center().y - galley.size().y / 2.0);
            painter.galley(pos, galley, text_color);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

pub fn primary_button(t: &Tokens, label: &str) -> PillButton {
    PillButton::new(t, ButtonKind::Primary, label)
}

pub fn secondary_button(t: &Tokens, label: &str) -> PillButton {
    PillButton::new(t, ButtonKind::Secondary, label)
}

pub fn ghost_button(t: &Tokens, label: &str) -> PillButton {
    PillButton::new(t, ButtonKind::Ghost, label)
}

/// Destructive action (coral).
pub fn danger_button(t: &Tokens, label: &str) -> PillButton {
    PillButton::new(t, ButtonKind::Danger, label)
}

/// Confirm action of a destructive dialog.
pub fn danger_filled_button(t: &Tokens, label: &str) -> PillButton {
    PillButton::new(t, ButtonKind::Danger, label)
}

/// Outlined button for the ink floating bar.
pub fn bar_button(t: &Tokens, label: &str) -> PillButton {
    PillButton::new(t, ButtonKind::OnInk, label).small()
}

// ---------------------------------------------------------------------------------------------
// Cards
// ---------------------------------------------------------------------------------------------

/// Frame of a card: surface fill, hairline border, radius 24, padding 20.
pub fn card_frame(t: &Tokens, fill: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(t.hairline())
        .corner_radius(radius::CARD)
        .inner_margin(Margin::same(space::L as i8))
}

/// Bordered surface with generous padding, full width.
pub fn card<R>(ui: &mut Ui, t: &Tokens, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_filled(ui, t, t.surface, add)
}

/// Card with a custom (pastel) fill.
pub fn card_filled<R>(ui: &mut Ui, t: &Tokens, fill: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame(t, fill)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Frame of a list row (a card in a list); lilac when selected.
pub fn row_frame(t: &Tokens, selected: bool) -> Frame {
    Frame::new()
        .fill(if selected { t.lilac } else { t.surface })
        .stroke(t.hairline())
        .corner_radius(radius::CARD)
        .inner_margin(Margin::symmetric(space::L as i8, space::M as i8))
}

/// Centred explanation shown when a list is empty.
pub fn empty_state(ui: &mut Ui, t: &Tokens, title: &str, body: Option<&str>) {
    ui.add_space(space::XXL);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(title)
                .font(FontId::new(size::SECTION, theme::serif_italic()))
                .color(t.muted),
        );
        if let Some(body) = body {
            ui.label(muted(t, body));
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Tags, keycaps, pulse
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    /// Allowed, done, ready.
    Mint,
    /// Waiting, in progress.
    Sun,
    /// Live, recording, error.
    Coral,
    /// Information.
    Lilac,
    Pink,
}

fn tag_colours(t: &Tokens, kind: TagKind) -> (Color32, Color32) {
    match kind {
        TagKind::Mint => (t.mint, t.ink),
        TagKind::Sun => (t.sun, t.ink),
        TagKind::Coral => (t.coral, t.on_coral),
        TagKind::Lilac => (t.lilac, t.ink),
        TagKind::Pink => (t.pink, t.ink),
    }
}

/// Small pastel pill.
pub fn tag(ui: &mut Ui, t: &Tokens, text: &str, kind: TagKind) -> Response {
    let (fill, color) = tag_colours(t, kind);
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::new(size::SMALL, theme::semibold()),
        color,
    );
    let size = vec2(galley.size().x + 2.0 * space::M, theme::TAG_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(radius::PILL), fill);
        painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    response
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeycapSize {
    Small,
    Large,
}

impl KeycapSize {
    fn height(self) -> f32 {
        match self {
            Self::Small => 28.0,
            Self::Large => 52.0,
        }
    }

    fn font(self) -> f32 {
        match self {
            Self::Small => size::SMALL + 1.0,
            Self::Large => size::TITLE + 2.0,
        }
    }
}

/// One keycap: a small rounded rectangle with a 2 px bottom border.
pub fn keycap(ui: &mut Ui, t: &Tokens, key: &str, key_size: KeycapSize) -> Response {
    let bottom = 2.0;
    // Modifier symbols (⌥ ⌘ ⇧ ⌃) are drawn small by their font: scale them up.
    let is_symbol = key.chars().count() == 1 && !key.chars().all(char::is_alphanumeric);
    let font_size = if is_symbol {
        key_size.font() * 1.45
    } else {
        key_size.font()
    };
    let galley = ui.painter().layout_no_wrap(
        key.to_owned(),
        FontId::new(font_size, theme::semibold()),
        t.ink,
    );
    let height = key_size.height();
    let width = (galley.size().x + 2.0 * space::M).max(height * 0.9);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height + bottom), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, key));
    if ui.is_rect_visible(rect) {
        let round = CornerRadius::same(radius::KEYCAP);
        let painter = ui.painter();
        painter.rect_filled(rect, round, Tokens::faded(t.ink, 0.35));
        let face = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - bottom));
        painter.rect_filled(face, round, t.surface);
        painter.rect_stroke(face, round, t.hairline(), StrokeKind::Inside);
        painter.galley(face.center() - galley.size() / 2.0, galley, t.ink);
    }
    response
}

/// The keys of a shortcut, side by side.
pub fn keycaps(ui: &mut Ui, t: &Tokens, keys: &[String], key_size: KeycapSize) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        for key in keys {
            keycap(ui, t, key, key_size);
        }
    });
}

/// Opacity of a live element at `time` seconds: 0.5 to 1 over `PULSE_PERIOD`.
pub fn pulse_opacity(time: f64) -> f32 {
    let phase = (time / f64::from(theme::PULSE_PERIOD)).fract() * std::f64::consts::TAU;
    0.75 + 0.25 * phase.sin() as f32
}

/// Small coral dot that pulses gently (recording indicator).
pub fn pulse_dot(ui: &mut Ui, t: &Tokens) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    let time = ui.input(|i| i.time);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(60));
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(
            rect.center(),
            5.0,
            Tokens::faded(t.coral, pulse_opacity(time)),
        );
    }
    response
}

/// Coral recording dot that blinks with the clock: full when `on`, faded otherwise. Unlike
/// [`pulse_dot`] it asks for no frames of its own (the caller already redraws every second).
pub fn blink_dot(ui: &mut Ui, t: &Tokens, on: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let opacity = if on { 1.0 } else { 0.5 };
        ui.painter()
            .circle_filled(rect.center(), 5.0, Tokens::faded(t.coral, opacity));
    }
    response
}

// ---------------------------------------------------------------------------------------------
// Navigation, tabs, toggles
// ---------------------------------------------------------------------------------------------

/// Sidebar entry: a full-width pill, ink when selected.
pub fn nav_item(
    ui: &mut Ui,
    t: &Tokens,
    label: &str,
    icon: Option<crate::icons::Icon>,
    selected: bool,
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), CONTROL_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, label));
    if ui.is_rect_visible(rect) {
        let anim =
            ui.ctx()
                .animate_bool_with_time(response.id, response.hovered(), theme::HOVER_TIME);
        let fill = if selected {
            t.ink
        } else {
            Color32::TRANSPARENT.lerp_to_gamma(t.hover_fill(), anim)
        };
        let round = CornerRadius::same(radius::PILL);
        let painter = ui.painter();
        painter.rect_filled(rect, round, fill);
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                round,
                Stroke::new(theme::FOCUS_WIDTH, t.violet),
                StrokeKind::Inside,
            );
        }
        let (family, color) = if selected {
            (theme::semibold(), t.on_ink)
        } else {
            (theme::medium(), t.ink)
        };
        // Long labels are cut with an ellipsis; the full text stays in the hover text and
        // the accessibility label.
        let icon_size = 18.0;
        let icon_room = if icon.is_some() {
            icon_size + space::M
        } else {
            0.0
        };
        if let Some(icon) = icon {
            let icon_rect = egui::Rect::from_center_size(
                rect.left_center() + vec2(space::L + icon_size / 2.0, 0.0),
                vec2(icon_size, icon_size),
            );
            crate::icons::paint(painter, icon_rect, icon, color);
        }
        let mut job =
            LayoutJob::simple_singleline(label.to_owned(), FontId::new(size::BODY, family), color);
        job.wrap =
            egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0 * space::L - icon_room);
        let galley = painter.layout_job(job);
        let pos = rect.left_center() + vec2(space::L + icon_room, -galley.size().y / 2.0);
        let truncated = galley.elided;
        painter.galley(pos, galley, color);
        if truncated {
            return response.on_hover_text(label);
        }
    }
    response
}

/// Square check box for row selection. Does not change `checked`: the caller reacts to the click.
pub fn check_box(ui: &mut Ui, t: &Tokens, checked: bool, label: &str) -> Response {
    let side = 24.0;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, checked, label));
    if ui.is_rect_visible(rect) {
        let anim = ui.ctx().animate_bool_with_time(
            response.id,
            response.hovered() || response.has_focus(),
            theme::HOVER_TIME,
        );
        let fill = if checked {
            t.ink
        } else {
            t.surface.lerp_to_gamma(t.hover_fill(), anim)
        };
        let round = CornerRadius::same(radius::KEYCAP - 1);
        let boxed = rect.shrink(1.0);
        let painter = ui.painter();
        painter.rect_filled(boxed, round, fill);
        painter.rect_stroke(
            boxed,
            round,
            Stroke::new(theme::OUTLINE_WIDTH, t.ink),
            StrokeKind::Inside,
        );
        if checked {
            let c = boxed.center();
            let stroke = Stroke::new(2.0, t.on_ink);
            painter.line_segment([c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0)], stroke);
            painter.line_segment([c + vec2(-1.5, 4.0), c + vec2(5.5, -4.0)], stroke);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(1.0),
                round,
                Stroke::new(theme::FOCUS_WIDTH, t.violet),
                StrokeKind::Outside,
            );
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Round radio button with its label on the right. The caller reacts to the click.
pub fn radio(ui: &mut Ui, t: &Tokens, selected: bool, label: &str) -> Response {
    let side = 22.0;
    let gap = space::M - 2.0;
    let wrap = (ui.available_width() - side - gap).max(40.0);
    let galley = ui.painter().layout(
        label.to_owned(),
        FontId::new(size::BODY, egui::FontFamily::Proportional),
        t.ink,
        wrap,
    );
    let height = side.max(galley.size().y);
    let (rect, response) =
        ui.allocate_exact_size(vec2(side + gap + galley.size().x, height), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, label));
    if ui.is_rect_visible(rect) {
        let anim = ui.ctx().animate_bool_with_time(
            response.id,
            response.hovered() || response.has_focus(),
            theme::HOVER_TIME,
        );
        let center = pos2(rect.left() + side / 2.0, rect.center().y);
        let painter = ui.painter();
        painter.circle_filled(
            center,
            side / 2.0 - 1.0,
            t.surface.lerp_to_gamma(t.hover_fill(), anim),
        );
        painter.circle_stroke(
            center,
            side / 2.0 - 1.0,
            Stroke::new(theme::OUTLINE_WIDTH, t.ink),
        );
        if selected {
            painter.circle_filled(center, side / 2.0 - 5.0, t.violet);
        }
        if response.has_focus() {
            painter.circle_stroke(
                center,
                side / 2.0 + 1.0,
                Stroke::new(theme::FOCUS_WIDTH, t.violet),
            );
        }
        painter.galley(
            pos2(
                rect.left() + side + gap,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            t.ink,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pill switch with its label on the right. Toggles `on` and marks the response changed when
/// clicked. Accessible as a checkbox.
pub fn switch(ui: &mut Ui, t: &Tokens, on: &mut bool, label: &str) -> Response {
    let (track_w, track_h) = theme::TOGGLE_SIZE;
    let gap = space::M - 2.0;
    let wrap = (ui.available_width() - track_w - gap).max(40.0);
    let galley = ui.painter().layout(
        label.to_owned(),
        FontId::new(size::BODY, egui::FontFamily::Proportional),
        t.ink,
        wrap,
    );
    let height = track_h.max(galley.size().y);
    let width = track_w + gap + galley.size().x;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let enabled = ui.is_enabled();
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let value = *on;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, value, label));
    if ui.is_rect_visible(rect) {
        let anim = ui
            .ctx()
            .animate_bool_with_time(response.id, value, theme::TOGGLE_TIME);
        let track = Rect::from_min_size(
            pos2(rect.left(), rect.center().y - track_h / 2.0),
            vec2(track_w, track_h),
        );
        let off_fill = t.hover_fill().lerp_to_gamma(t.muted, 0.35);
        let mut fill = off_fill.lerp_to_gamma(t.violet, anim);
        let mut knob = t.muted.lerp_to_gamma(t.on_ink, anim);
        let mut text = t.ink;
        if !enabled {
            fill = Tokens::faded(fill, 0.45);
            knob = Tokens::faded(knob, 0.6);
            text = Tokens::faded(text, 0.5);
        }
        let painter = ui.painter();
        let round = CornerRadius::same(radius::PILL);
        painter.rect_filled(track, round, fill);
        let knob_radius = track_h / 2.0 - 3.0;
        let x = egui::lerp(
            (track.left() + knob_radius + 3.0)..=(track.right() - knob_radius - 3.0),
            anim,
        );
        painter.circle_filled(pos2(x, track.center().y), knob_radius, knob);
        if response.has_focus() {
            painter.rect_stroke(
                track.expand(1.0),
                round,
                Stroke::new(theme::FOCUS_WIDTH, t.violet),
                StrokeKind::Outside,
            );
        }
        painter.galley(
            pos2(
                rect.left() + track_w + gap,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            text,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tab bar: a surface_alt pill track; the selected segment is an ink pill. Returns the index
/// clicked this frame. The track hugs its segments, and wraps onto several rows when too wide.
pub fn segmented(ui: &mut Ui, t: &Tokens, labels: &[String], selected: usize) -> Option<usize> {
    let mut clicked = None;
    let pad = 2.0 * (space::M + 2.0) + space::XS;
    let needed: f32 = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.clone(), FontId::new(size::BODY, theme::bold()), t.ink)
                .size()
                .x
                + pad
        })
        .sum::<f32>()
        + 2.0 * space::XS;
    let fits = needed <= ui.available_width();
    let corner = if fits {
        (theme::SMALL_CONTROL_HEIGHT / 2.0 + space::XS) as u8
    } else {
        space::L as u8
    };
    let mut draw = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = vec2(space::XS / 2.0, space::XS / 2.0);
        for (index, label) in labels.iter().enumerate() {
            let on = index == selected;
            let response = ui.add(PillButton::new(t, ButtonKind::Tab { selected: on }, label));
            response.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, label));
            if response.clicked() {
                clicked = Some(index);
            }
        }
    };
    Frame::new()
        .fill(t.surface_alt)
        .corner_radius(corner)
        .inner_margin(Margin::same(space::XS as i8))
        .show(ui, |ui| {
            if fits {
                ui.horizontal(&mut draw);
            } else {
                ui.horizontal_wrapped(&mut draw);
            }
        });
    clicked
}

/// Floating ink pill anchored at the bottom of `area` (a list's multi-select bar). Text drawn
/// in it is `on_ink`.
pub fn floating_bar(ctx: &Context, t: &Tokens, id: Id, area: Rect, add: impl FnOnce(&mut Ui)) {
    Area::new(id)
        .order(Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(pos2(area.center().x, area.bottom() - space::XL))
        .show(ctx, |ui| {
            Frame::new()
                .fill(t.ink)
                .corner_radius(radius::PILL)
                .inner_margin(Margin::symmetric(space::XL as i8 - 4, space::S as i8))
                .show(ui, |ui| {
                    ui.visuals_mut().override_text_color = Some(t.on_ink);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::M;
                        add(ui);
                    });
                });
        });
}

/// Height of the clear title bar in this window's points (the interface size scales points,
/// not the system title bar).
pub fn titlebar_height(ctx: &Context) -> f32 {
    theme::TITLEBAR_HEIGHT / ctx.zoom_factor()
}

/// Moves the window when the clear title bar band at its top is dragged. Call it after the
/// rest of the window, so that the band is above it; nothing else should sit in the band.
pub fn window_drag_band(ui: &Ui) {
    let ctx = ui.ctx();
    let screen = ctx.content_rect();
    let band = Rect::from_min_size(screen.min, vec2(screen.width(), titlebar_height(ctx)));
    let id = Id::unique(("window-drag-band", ctx.viewport_id()));
    let response = ui.interact(band, id, Sense::click_and_drag());
    if response.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// Centred content column of at most `CONTENT_MAX_WIDTH`, with a constant top padding.
pub fn content_column<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let avail = ui.available_rect_before_wrap();
    let width = theme::CONTENT_MAX_WIDTH.min((avail.width() - 2.0 * space::XL).max(0.0));
    let left = avail.center().x - width / 2.0;
    // Below the clear title bar of the window.
    let top = avail.top() + space::L.max(titlebar_height(ui.ctx()) + space::XS);
    let rect = Rect::from_min_max(pos2(left, top), pos2(left + width, avail.bottom().max(top)));
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_width(width);
        add(ui)
    })
    .inner
}

/// Text of a confirmation dialog.
#[derive(Debug)]
pub struct ConfirmText<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub confirm: &'a str,
    pub cancel: &'a str,
}

/// Frame of a modal dialog.
pub fn modal_frame(t: &Tokens) -> Frame {
    Frame::new()
        .fill(t.surface)
        .stroke(t.hairline())
        .corner_radius(radius::CARD)
        .inner_margin(Margin::same(space::L as i8 + 4))
}

/// Title of a dialog: serif, section size.
pub fn dialog_title(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.add(egui::Label::new(title_job(text, size::SECTION, t.ink)).wrap());
}

/// Modal confirmation. `Some(true)` = confirmed, `Some(false)` = cancelled (button, Escape or
/// click outside), `None` = still open.
pub fn confirm_modal(ctx: &Context, t: &Tokens, id: Id, text: &ConfirmText<'_>) -> Option<bool> {
    confirm_modal_with(ctx, t, id, text, |_| {})
}

/// [`confirm_modal`] with extra content (`extra`) between the text and the buttons.
pub fn confirm_modal_with(
    ctx: &Context,
    t: &Tokens,
    id: Id,
    text: &ConfirmText<'_>,
    extra: impl FnOnce(&mut Ui),
) -> Option<bool> {
    let response = Modal::new(id).frame(modal_frame(t)).show(ctx, |ui| {
        ui.set_width(theme::MODAL_WIDTH);
        // The title can hold user text (a phrase, a name): no markup is read in it.
        ui.add(
            egui::Label::new(
                RichText::new(text.title)
                    .font(FontId::new(size::SECTION, theme::serif()))
                    .color(t.ink),
            )
            .wrap(),
        );
        ui.add_space(space::S);
        ui.label(RichText::new(text.body).color(t.ink));
        extra(ui);
        ui.add_space(space::L);
        let mut decision = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(danger_filled_button(t, text.confirm)).clicked() {
                decision = Some(true);
            }
            if ui.add(secondary_button(t, text.cancel)).clicked() {
                decision = Some(false);
            }
        });
        decision
    });
    match response.inner {
        Some(d) => Some(d),
        None if response.should_close() => Some(false),
        None => None,
    }
}

/// Check box with its label and an optional small hint under it; a click on the box or the
/// label flips `checked`.
pub fn check_row(ui: &mut Ui, t: &Tokens, checked: &mut bool, label: &str, hint: Option<&str>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        let mut clicked = check_box(ui, t, *checked, label).clicked();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(3.0);
            clicked |= ui
                .add(
                    egui::Label::new(RichText::new(label).color(t.ink))
                        .wrap()
                        .selectable(false)
                        .sense(Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
            if let Some(hint) = hint {
                ui.add(egui::Label::new(small_muted(t, hint)).wrap());
            }
        });
        if clicked {
            *checked = !*checked;
        }
    });
}

/// Dropdown over `options`; returns the newly chosen value, if any. `label` is the
/// accessible name.
pub fn dropdown<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    current: &T,
    options: &[(T, String)],
) -> Option<T> {
    let selected_text = options
        .iter()
        .find(|(value, _)| value == current)
        .map(|(_, text)| text.clone())
        .unwrap_or_default();
    let mut chosen = None;
    let response = ComboBox::from_id_salt(id)
        .selected_text(selected_text)
        .width(ui.spacing().combo_width)
        .show_ui(ui, |ui| {
            for (value, text) in options {
                if ui.selectable_label(value == current, text).clicked() {
                    chosen = Some(value.clone());
                }
            }
        });
    response
        .response
        .widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, label));
    chosen
}

/// One row of a settings form. The label sits in a fixed left column (wrapping, aligned with the
/// top of the control); the control goes in the second column at the standard control width,
/// shrinking with the window but never below `CONTROL_MIN_WIDTH`; the optional hint is shown
/// under the control. The control closure receives the id of the label for
/// `Response::labelled_by`.
pub fn form_row<R>(
    ui: &mut Ui,
    t: &Tokens,
    label: &str,
    hint: Option<&str>,
    add: impl FnOnce(&mut Ui, Id) -> R,
) -> R {
    let gap = space::L;
    let available = ui.available_width();
    let label_width = theme::FORM_LABEL_WIDTH.min((available * 0.4).max(0.0));
    let column_width = (available - label_width - gap).max(theme::CONTROL_MIN_WIDTH);
    let control_width = column_width.clamp(theme::CONTROL_MIN_WIDTH, theme::CONTROL_WIDTH);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let label_id = ui
            .allocate_ui_with_layout(vec2(label_width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(label_width);
                ui.spacing_mut().item_spacing.y = 0.0;
                // Centre the first line of text on the control next to it.
                let line = ui.text_style_height(&egui::TextStyle::Body);
                ui.add_space(((CONTROL_HEIGHT - line) / 2.0).max(0.0));
                ui.add(egui::Label::new(RichText::new(label).family(theme::medium())).wrap())
                    .id
            })
            .inner;
        ui.allocate_ui_with_layout(
            vec2(column_width, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(column_width);
                let spacing = ui.spacing_mut();
                spacing.combo_width = control_width;
                spacing.text_edit_width = control_width;
                spacing.slider_width = control_width;
                spacing.item_spacing.y = space::XS;
                let result = add(ui, label_id);
                if let Some(hint) = hint {
                    ui.add(egui::Label::new(small_muted(t, hint)).wrap());
                }
                result
            },
        )
        .inner
    })
    .inner
}

/// Gap between two rows of a form or two stacked switches.
pub fn row_gap(ui: &mut Ui) {
    ui.add_space(space::S);
}

/// Progress bar: a pill track and a violet fill.
pub fn progress_bar(ui: &mut Ui, t: &Tokens, fraction: f32) -> Response {
    let height = 10.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let fraction = fraction.clamp(0.0, 1.0);
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::ProgressIndicator,
            true,
            format!("{:.0}%", fraction * 100.0),
        )
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let round = CornerRadius::same(radius::PILL);
        painter.rect_filled(rect, round, t.surface_alt);
        painter.rect_stroke(rect, round, t.hairline(), StrokeKind::Inside);
        if fraction > 0.0 {
            let mut fill = rect;
            fill.set_width((rect.width() * fraction).max(height));
            painter.rect_filled(fill, round, t.violet);
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_split_into_regular_and_italic() {
        assert_eq!(
            parse_marked("Bonjour, *on dicte ?*"),
            vec![
                Piece::Text("Bonjour, ".into()),
                Piece::Italic("on dicte ?".into())
            ]
        );
        assert_eq!(parse_marked("Plain"), vec![Piece::Text("Plain".into())]);
        assert_eq!(parse_marked("*all*"), vec![Piece::Italic("all".into())]);
        assert!(parse_marked("").is_empty());
    }

    #[test]
    fn unclosed_mark_italicises_the_rest() {
        assert_eq!(
            parse_marked("a *b c"),
            vec![Piece::Text("a ".into()), Piece::Italic("b c".into())]
        );
    }

    #[test]
    fn shortcut_placeholder_becomes_a_piece() {
        let text = format!("Hold {SHORTCUT_MARK} and *speak.*");
        assert_eq!(
            parse_marked(&text),
            vec![
                Piece::Text("Hold ".into()),
                Piece::Shortcut,
                Piece::Text(" and ".into()),
                Piece::Italic("speak.".into()),
            ]
        );
    }

    #[test]
    fn plain_text_drops_the_markup() {
        assert_eq!(plain_text("Vos *réunions*"), "Vos réunions");
        assert_eq!(plain_text(&format!("a {SHORTCUT_MARK} b")), "a  b");
    }

    #[test]
    fn title_job_uses_the_serif_faces() {
        let job = title_job("Vos *réunions*", 40.0, Color32::BLACK);
        assert_eq!(job.text, "Vos réunions");
        assert_eq!(job.sections.len(), 2);
        assert_eq!(job.sections[0].format.font_id.family, theme::serif());
        assert_eq!(job.sections[1].format.font_id.family, theme::serif_italic());
    }

    #[test]
    fn pulse_stays_between_half_and_full() {
        for i in 0..120 {
            let o = pulse_opacity(f64::from(i) / 50.0);
            assert!((0.5..=1.0).contains(&o), "{o}");
        }
    }
}
