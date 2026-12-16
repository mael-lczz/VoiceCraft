//! Design tokens. The only module allowed to contain colour and size literals.

use std::sync::Arc;

use cv_domain::settings::Theme as ThemeSetting;
use egui::{
    Color32, ColorImage, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Margin, Shadow, Stroke, Style, TextStyle, TextureHandle, TextureOptions, Theme,
    ThemePreference, Visuals, vec2,
};

/// Spacing scale.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

/// Corner radii.
pub mod radius {
    /// Inputs and drop-downs.
    pub const CONTROL: u8 = 10;
    /// Cards and dialogs.
    pub const CARD: u8 = 16;
    /// Hero card.
    pub const HERO: u8 = 20;
    /// Keycaps.
    pub const KEYCAP: u8 = 8;
    /// Fully rounded ends (pills): egui clamps it to half the height.
    pub const PILL: u8 = 255;
}

/// Type scale.
pub mod size {
    pub const SMALL: f32 = 13.0;
    pub const BODY: f32 = 15.0;
    pub const HEADING: f32 = 17.0;
    pub const TITLE: f32 = 20.0;
    /// Large numerals (clock, live timer).
    pub const DISPLAY: f32 = 24.0;
    /// Section titles (serif).
    pub const SECTION: f32 = 21.0;
    /// Page titles (serif).
    pub const PAGE_TITLE: f32 = 30.0;
    /// Hero line (serif).
    pub const HERO: f32 = 28.0;
    /// Numbers in stat tiles (serif).
    pub const STAT: f32 = 32.0;
    /// Application name in the sidebar (serif).
    pub const BRAND: f32 = 20.0;
}

/// Sidebar width, content column width (it follows the window up to this) and control height.
pub const SIDEBAR_WIDTH: f32 = 196.0;
pub const CONTENT_MAX_WIDTH: f32 = 1040.0;
pub const CONTROL_HEIGHT: f32 = 32.0;
/// Height of the clear title bar of the windows (macOS points): the content runs under it and
/// leaves this band to the window buttons and to moving the window.
pub const TITLEBAR_HEIGHT: f32 = 28.0;
/// Height of small buttons.
pub const SMALL_CONTROL_HEIGHT: f32 = 28.0;
/// Height of large buttons (main action of a screen).
pub const LARGE_CONTROL_HEIGHT: f32 = 38.0;
/// Height of a tag.
pub const TAG_HEIGHT: f32 = 22.0;
/// Pill switch.
pub const TOGGLE_SIZE: (f32, f32) = (34.0, 20.0);
/// Application icon in the sidebar.
pub const ICON_SIZE: f32 = 26.0;
/// Settings forms: fixed label column, standard control width, and the smallest width a
/// control may shrink to.
pub const FORM_LABEL_WIDTH: f32 = 190.0;
pub const CONTROL_WIDTH: f32 = 240.0;
pub const CONTROL_MIN_WIDTH: f32 = 160.0;
/// Width of the prompt list next to the prompt editor.
pub const LIST_WIDTH: f32 = 220.0;
/// Width of confirmation dialogs.
pub const MODAL_WIDTH: f32 = 400.0;
/// Height of a nav item or a list row's minimum.
pub const ROW_MIN_HEIGHT: f32 = 34.0;
/// Width of every border.
pub const BORDER_WIDTH: f32 = 1.0;
/// Width of the border of secondary buttons.
pub const OUTLINE_WIDTH: f32 = 1.5;
/// Width of the focus ring.
pub const FOCUS_WIDTH: f32 = 2.0;
/// Duration of hover and toggle animations, in seconds.
pub const HOVER_TIME: f32 = 0.12;
pub const TOGGLE_TIME: f32 = 0.15;
/// Period of the pulse of live elements, in seconds.
pub const PULSE_PERIOD: f32 = 1.2;

const SELECTION_ALPHA: u8 = 70;
/// Share of ink mixed into a fill on hover.
const HOVER_MIX: f32 = 0.08;

/// Colour tokens of one theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tokens {
    pub dark: bool,
    /// Window background.
    pub canvas: Color32,
    /// Cards and inputs.
    pub surface: Color32,
    /// Sidebar, segmented tracks, subtle fills.
    pub surface_alt: Color32,
    /// Main text and primary button fill.
    pub ink: Color32,
    /// Text on an `ink` fill.
    pub on_ink: Color32,
    /// Secondary text.
    pub muted: Color32,
    /// Borders and dividers.
    pub line: Color32,
    /// Brand accent.
    pub violet: Color32,
    pub lilac: Color32,
    pub pink: Color32,
    pub coral: Color32,
    pub sun: Color32,
    pub mint: Color32,
    /// Text on a `coral` fill (near-black in both themes).
    pub on_coral: Color32,
    pub danger_text: Color32,
}

impl Tokens {
    pub const LIGHT: Self = Self {
        dark: false,
        canvas: Color32::from_rgb(0xFF, 0xFC, 0xEE),
        surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        surface_alt: Color32::from_rgb(0xF5, 0xEF, 0xD9),
        ink: Color32::from_rgb(0x1B, 0x1A, 0x17),
        on_ink: Color32::from_rgb(0xFF, 0xFC, 0xEE),
        muted: Color32::from_rgb(0x6F, 0x69, 0x5C),
        // Ink at 14 %.
        line: Color32::from_rgba_premultiplied(4, 4, 3, 36),
        violet: Color32::from_rgb(0x7C, 0x4D, 0xFF),
        lilac: Color32::from_rgb(0xEA, 0xDC, 0xFF),
        pink: Color32::from_rgb(0xFF, 0xD3, 0xF1),
        coral: Color32::from_rgb(0xFF, 0x73, 0x50),
        sun: Color32::from_rgb(0xFF, 0xD2, 0x7A),
        mint: Color32::from_rgb(0xCF, 0xF2, 0xDA),
        on_coral: Color32::from_rgb(0x1B, 0x1A, 0x17),
        danger_text: Color32::from_rgb(0xB4, 0x23, 0x18),
    };

    pub const DARK: Self = Self {
        dark: true,
        canvas: Color32::from_rgb(0x14, 0x12, 0x18),
        surface: Color32::from_rgb(0x1F, 0x1C, 0x25),
        surface_alt: Color32::from_rgb(0x2A, 0x26, 0x32),
        ink: Color32::from_rgb(0xF7, 0xF3, 0xE6),
        on_ink: Color32::from_rgb(0x14, 0x12, 0x18),
        muted: Color32::from_rgb(0xA8, 0xA2, 0xB3),
        // White at 14 %.
        line: Color32::from_rgba_premultiplied(36, 36, 36, 36),
        violet: Color32::from_rgb(0xA9, 0x8B, 0xFF),
        lilac: Color32::from_rgb(0x3B, 0x30, 0x52),
        pink: Color32::from_rgb(0x4A, 0x2D, 0x45),
        coral: Color32::from_rgb(0xFF, 0x8C, 0x6E),
        sun: Color32::from_rgb(0x4D, 0x3F, 0x22),
        mint: Color32::from_rgb(0x21, 0x3D, 0x2E),
        on_coral: Color32::from_rgb(0x1B, 0x1A, 0x17),
        danger_text: Color32::from_rgb(0xFF, 0x9B, 0x8A),
    };

    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self::LIGHT,
            Theme::Dark => Self::DARK,
        }
    }

    /// Violet at a translucent alpha: the background of selected text.
    pub fn selection(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.violet.r(),
            self.violet.g(),
            self.violet.b(),
            SELECTION_ALPHA,
        )
    }

    /// Fill of a hovered control: its resting fill with a little ink mixed in.
    pub fn hover_of(&self, fill: Color32) -> Color32 {
        fill.lerp_to_gamma(self.ink, HOVER_MIX)
    }

    /// Fill of a hovered subtle control (ghost buttons, nav items).
    pub fn hover_fill(&self) -> Color32 {
        self.hover_of(self.surface_alt)
    }

    /// Hairline stroke.
    pub fn hairline(&self) -> Stroke {
        Stroke::new(BORDER_WIDTH, self.line)
    }

    /// Opacity-scaled copy of a colour (disabled controls, pulses).
    pub fn faded(color: Color32, factor: f32) -> Color32 {
        color.gamma_multiply(factor.clamp(0.0, 1.0))
    }
}

/// Tokens of the theme currently active in `ctx`.
pub fn tokens(ctx: &Context) -> Tokens {
    Tokens::for_theme(ctx.theme())
}

/// Maps the user setting to egui's preference (System follows `ctx.system_theme()`).
pub fn preference(setting: ThemeSetting) -> ThemePreference {
    match setting {
        ThemeSetting::System => ThemePreference::System,
        ThemeSetting::Light => ThemePreference::Light,
        ThemeSetting::Dark => ThemePreference::Dark,
    }
}

fn named(name: &str) -> FontFamily {
    FontFamily::Name(Arc::from(name))
}

/// Display face (Instrument Serif regular).
pub fn serif() -> FontFamily {
    named("serif")
}

/// Display face, italic.
pub fn serif_italic() -> FontFamily {
    named("serif-italic")
}

/// DM Sans medium.
pub fn medium() -> FontFamily {
    named("sans-500")
}

/// DM Sans semibold.
pub fn semibold() -> FontFamily {
    named("sans-600")
}

/// DM Sans bold.
pub fn bold() -> FontFamily {
    named("sans-700")
}

/// macOS font that contains the keyboard modifier symbols.
const SYSTEM_SYMBOLS_FONT: &str = "/System/Library/Fonts/Apple Symbols.ttf";

/// Embeds Instrument Serif and DM Sans; egui's default fonts stay as fallback for missing glyphs.
pub fn install_fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let faces: [(&str, &'static [u8]); 6] = [
        (
            "DMSans-400",
            include_bytes!("../assets/fonts/DMSans-400.ttf").as_slice(),
        ),
        (
            "DMSans-500",
            include_bytes!("../assets/fonts/DMSans-500.ttf").as_slice(),
        ),
        (
            "DMSans-600",
            include_bytes!("../assets/fonts/DMSans-600.ttf").as_slice(),
        ),
        (
            "DMSans-700",
            include_bytes!("../assets/fonts/DMSans-700.ttf").as_slice(),
        ),
        (
            "InstrumentSerif-Regular",
            include_bytes!("../assets/fonts/InstrumentSerif-Regular.ttf").as_slice(),
        ),
        (
            "InstrumentSerif-Italic",
            include_bytes!("../assets/fonts/InstrumentSerif-Italic.ttf").as_slice(),
        ),
    ];
    for (name, bytes) in faces {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let mut fallback: Vec<String> = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // Key symbols (⌘ ⌥ ⌃ ⇧) are not in DM Sans or egui's fonts: read macOS's own symbol font at
    // runtime (not redistributed). Without it the shortcut still shows its key name.
    if let Ok(bytes) = std::fs::read(SYSTEM_SYMBOLS_FONT) {
        defs.font_data.insert(
            "system-symbols".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fallback.push("system-symbols".to_owned());
    }
    for (family, name) in [
        (FontFamily::Proportional, "DMSans-400"),
        (medium(), "DMSans-500"),
        (semibold(), "DMSans-600"),
        (bold(), "DMSans-700"),
        (serif(), "InstrumentSerif-Regular"),
        (serif_italic(), "InstrumentSerif-Italic"),
    ] {
        let mut list = vec![name.to_owned()];
        list.extend(fallback.iter().filter(|f| *f != name).cloned());
        defs.families.insert(family, list);
    }
    ctx.set_fonts(defs);
    install_system_glyphs(ctx);
}

/// Emojis in colour, and any character the fonts above do not have, drawn by macOS.
fn install_system_glyphs(ctx: &Context) {
    use egui::epaint::text::{FontPriority, GlyphRasterizer, GlyphRasterizerRequest};
    use egui::epaint::text::{GlyphBitmap, RasterizedGlyph, has_emoji_presentation};
    fn draw(request: &GlyphRasterizerRequest<'_>) -> Option<RasterizedGlyph> {
        let g = cv_platform_macos::glyphs::draw(request.cluster, request.font_size_px)?;
        Some(RasterizedGlyph {
            bitmap: GlyphBitmap {
                image: ColorImage::from_rgba_premultiplied([g.width, g.height], &g.rgba),
                offset_px: egui::vec2(g.left, g.top),
                is_color: g.color,
            },
            advance_px: g.advance,
        })
    }
    ctx.add_glyph_rasterizer(
        GlyphRasterizer::new("voicecraft::emojis", |request| {
            let first = request.cluster.chars().next()?;
            if first.is_ascii_alphanumeric() && request.cluster.len() == 1 {
                return None;
            }
            (has_emoji_presentation(request.cluster)
                || cv_platform_macos::glyphs::is_pictograph(first))
            .then(|| draw(request))
            .flatten()
        })
        .with_priority(FontPriority::Highest),
    );
    ctx.add_glyph_rasterizer(GlyphRasterizer::new("voicecraft::other-scripts", draw));
}

/// The application icon as a texture, uploaded once. `None` if the embedded PNG cannot be read.
pub fn load_icon(ctx: &Context) -> Option<TextureHandle> {
    let image = decode_icon(include_bytes!("../assets/app-icon-128.png"))?;
    Some(ctx.load_texture("app-icon", image, TextureOptions::LINEAR))
}

fn decode_icon(bytes: &[u8]) -> Option<ColorImage> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    let data = buffer.get(..info.buffer_size())?;
    let size = [info.width as usize, info.height as usize];
    match info.color_type {
        png::ColorType::Rgba => Some(ColorImage::from_rgba_unmultiplied(size, data)),
        png::ColorType::Rgb => Some(ColorImage::from_rgb(size, data)),
        _ => None,
    }
}

fn style_for(t: &Tokens) -> Style {
    let mut style = Style::default();
    let mut v = if t.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let control = CornerRadius::same(radius::CONTROL);
    let hairline = t.hairline();

    v.override_text_color = None;
    v.panel_fill = t.canvas;
    v.window_fill = t.surface;
    v.window_stroke = hairline;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.window_corner_radius = CornerRadius::same(radius::CARD);
    v.menu_corner_radius = control;
    v.extreme_bg_color = t.surface;
    v.faint_bg_color = t.surface_alt;
    v.code_bg_color = t.surface_alt;
    v.hyperlink_color = t.violet;
    v.warn_fg_color = t.violet;
    v.error_fg_color = t.danger_text;
    v.selection.bg_fill = t.selection();
    // The violet ring around the focused input.
    v.selection.stroke = Stroke::new(FOCUS_WIDTH, t.violet);
    v.text_cursor.stroke = Stroke::new(2.0, t.violet);
    v.text_cursor.blink = false;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.striped = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.surface;
    w.noninteractive.weak_bg_fill = t.surface;
    w.noninteractive.bg_stroke = hairline;
    w.noninteractive.fg_stroke = Stroke::new(BORDER_WIDTH, t.ink);
    w.noninteractive.corner_radius = control;

    w.inactive.bg_fill = t.surface_alt;
    w.inactive.weak_bg_fill = t.surface;
    w.inactive.bg_stroke = hairline;
    w.inactive.fg_stroke = Stroke::new(BORDER_WIDTH, t.ink);
    w.inactive.corner_radius = control;

    w.hovered.bg_fill = t.hover_fill();
    w.hovered.weak_bg_fill = t.hover_of(t.surface);
    w.hovered.bg_stroke = Stroke::new(BORDER_WIDTH, t.muted);
    w.hovered.fg_stroke = Stroke::new(BORDER_WIDTH, t.ink);
    w.hovered.corner_radius = control;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = t.hover_fill();
    w.active.weak_bg_fill = t.hover_of(t.hover_of(t.surface));
    w.active.bg_stroke = Stroke::new(BORDER_WIDTH, t.ink);
    w.active.fg_stroke = Stroke::new(BORDER_WIDTH, t.ink);
    w.active.corner_radius = control;
    w.active.expansion = 0.0;

    w.open.bg_fill = t.surface_alt;
    w.open.weak_bg_fill = t.surface;
    w.open.bg_stroke = hairline;
    w.open.fg_stroke = Stroke::new(BORDER_WIDTH, t.ink);
    w.open.corner_radius = control;

    style.visuals = v;
    style.spacing.item_spacing = vec2(space::S, space::S);
    style.spacing.button_padding = vec2(space::M + 2.0, space::S);
    style.spacing.interact_size = vec2(CONTROL_HEIGHT, CONTROL_HEIGHT);
    style.spacing.combo_width = CONTROL_WIDTH;
    style.spacing.text_edit_width = CONTROL_WIDTH;
    style.spacing.slider_width = CONTROL_WIDTH;
    style.spacing.slider_rail_height = 8.0;
    style.spacing.window_margin = Margin::same(space::L as i8);
    style.spacing.menu_margin = Margin::same(space::S as i8);
    style.spacing.scroll.bar_width = 8.0;
    style.animation_time = HOVER_TIME;
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(size::SMALL, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(size::BODY, FontFamily::Proportional),
        ),
        (TextStyle::Button, FontId::new(size::BODY, semibold())),
        (TextStyle::Heading, FontId::new(size::HEADING, semibold())),
        (
            TextStyle::Monospace,
            FontId::new(size::BODY, FontFamily::Monospace),
        ),
    ]
    .into();
    style
}

/// Installs fonts and the light and dark styles. Call once at startup.
pub fn install(ctx: &Context) {
    install_fonts(ctx);
    ctx.set_style_of(Theme::Light, style_for(&Tokens::LIGHT));
    ctx.set_style_of(Theme::Dark, style_for(&Tokens::DARK));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(c: u8) -> f64 {
        let c = f64::from(c) / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(c: Color32) -> f64 {
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn light_and_dark_differ_and_match_the_spec() {
        assert_ne!(Tokens::LIGHT, Tokens::DARK);
        assert_eq!(Tokens::LIGHT.violet, Color32::from_rgb(0x7C, 0x4D, 0xFF));
        assert_eq!(Tokens::LIGHT.canvas, Color32::from_rgb(0xFF, 0xFC, 0xEE));
        assert_eq!(Tokens::DARK.canvas, Color32::from_rgb(0x14, 0x12, 0x18));
        assert_eq!(Tokens::DARK.violet, Color32::from_rgb(0xA9, 0x8B, 0xFF));
        assert_ne!(Tokens::LIGHT.dark, Tokens::DARK.dark);
    }

    #[test]
    fn lines_are_14_percent() {
        for t in [Tokens::LIGHT, Tokens::DARK] {
            assert!((f32::from(t.line.a()) / 255.0 - 0.14).abs() < 0.005);
        }
    }

    #[test]
    fn text_is_readable() {
        for t in [Tokens::LIGHT, Tokens::DARK] {
            assert!(contrast(t.ink, t.canvas) >= 7.0);
            assert!(contrast(t.muted, t.surface) >= 4.5);
            assert!(contrast(t.muted, t.canvas) >= 4.5);
            assert!(contrast(t.on_ink, t.ink) >= 7.0);
            assert!(contrast(t.danger_text, t.surface) >= 4.5);
            assert!(contrast(t.violet, t.canvas) >= 3.0);
            assert!(contrast(t.on_coral, t.coral) >= 4.5);
            for pastel in [t.lilac, t.pink, t.sun, t.mint] {
                assert!(contrast(t.ink, pastel) >= 7.0);
            }
        }
    }

    #[test]
    fn preference_mapping() {
        assert_eq!(preference(ThemeSetting::System), ThemePreference::System);
        assert_eq!(preference(ThemeSetting::Dark), ThemePreference::Dark);
        assert_eq!(preference(ThemeSetting::Light), ThemePreference::Light);
    }

    #[test]
    fn styles_follow_the_tokens() {
        let s = style_for(&Tokens::DARK);
        assert!(s.visuals.dark_mode);
        assert_eq!(s.visuals.panel_fill, Tokens::DARK.canvas);
        assert_eq!(s.visuals.window_shadow, Shadow::NONE);
    }

    #[test]
    fn embedded_icon_decodes() {
        let image = decode_icon(include_bytes!("../assets/app-icon-128.png"));
        assert!(image.is_some_and(|i| i.size == [128, 128]));
    }
}
