//! Design tokens. The only module allowed to contain colour and size literals.

use std::sync::Arc;

use cv_domain::settings::Theme as ThemeSetting;
use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, Style, TextStyle, Theme, ThemePreference, Visuals, vec2,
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
    pub const CONTROL: u8 = 6;
    pub const CARD: u8 = 10;
}

/// Type scale.
pub mod size {
    pub const SMALL: f32 = 12.0;
    pub const BODY: f32 = 14.0;
    pub const HEADING: f32 = 16.0;
    pub const TITLE: f32 = 20.0;
    pub const DISPLAY: f32 = 26.0;
}

/// Sidebar width, content column width and control height.
pub const SIDEBAR_WIDTH: f32 = 184.0;
pub const CONTENT_MAX_WIDTH: f32 = 720.0;
pub const CONTROL_HEIGHT: f32 = 32.0;
/// Settings forms: fixed label column, standard control width, and the smallest width a
/// control may shrink to.
pub const FORM_LABEL_WIDTH: f32 = 200.0;
pub const CONTROL_WIDTH: f32 = 260.0;
pub const CONTROL_MIN_WIDTH: f32 = 160.0;
/// Width of the prompt list next to the prompt editor.
pub const LIST_WIDTH: f32 = 220.0;
/// Width of confirmation dialogs.
pub const MODAL_WIDTH: f32 = 380.0;
/// Height of a nav item or a list row's minimum.
pub const ROW_MIN_HEIGHT: f32 = 40.0;
/// Width of every border.
pub const BORDER_WIDTH: f32 = 1.0;

const SELECTION_ALPHA: u8 = 46; // 18 %

/// Colour tokens of one theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tokens {
    pub dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub danger: Color32,
}

impl Tokens {
    pub const LIGHT: Self = Self {
        dark: false,
        bg: Color32::from_rgb(0xF5, 0xF1, 0xEA),
        surface: Color32::from_rgb(0xFB, 0xF8, 0xF3),
        surface_alt: Color32::from_rgb(0xEF, 0xE9, 0xDF),
        border: Color32::from_rgb(0xE2, 0xDA, 0xCC),
        text: Color32::from_rgb(0x1E, 0x1B, 0x17),
        text_muted: Color32::from_rgb(0x6E, 0x66, 0x5B),
        accent: Color32::from_rgb(0xA9, 0x50, 0x2A),
        accent_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        danger: Color32::from_rgb(0xB3, 0x26, 0x1E),
    };

    pub const DARK: Self = Self {
        dark: true,
        bg: Color32::from_rgb(0x1A, 0x18, 0x16),
        surface: Color32::from_rgb(0x22, 0x1F, 0x1C),
        surface_alt: Color32::from_rgb(0x2A, 0x26, 0x22),
        border: Color32::from_rgb(0x36, 0x31, 0x2B),
        text: Color32::from_rgb(0xEE, 0xE8, 0xDF),
        text_muted: Color32::from_rgb(0xA3, 0x9A, 0x8D),
        accent: Color32::from_rgb(0xD9, 0x77, 0x4E),
        accent_text: Color32::from_rgb(0x1A, 0x18, 0x16),
        danger: Color32::from_rgb(0xF2, 0x72, 0x6A),
    };

    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self::LIGHT,
            Theme::Dark => Self::DARK,
        }
    }

    /// Accent at 18 % alpha.
    pub fn selection(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.accent.r(),
            self.accent.g(),
            self.accent.b(),
            SELECTION_ALPHA,
        )
    }

    /// Fill of a hovered control (halfway between surface_alt and border).
    pub fn hover_fill(&self) -> Color32 {
        self.surface_alt.lerp_to_gamma(self.border, 0.5)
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

/// Font family for medium-weight text (buttons).
pub fn medium() -> FontFamily {
    FontFamily::Name(Arc::from("Inter-500"))
}

/// Font family for semibold text (headings).
pub fn semibold() -> FontFamily {
    FontFamily::Name(Arc::from("Inter-600"))
}

/// macOS font that contains the keyboard modifier symbols.
const SYSTEM_SYMBOLS_FONT: &str = "/System/Library/Fonts/Apple Symbols.ttf";

/// Embeds Inter; egui's default fonts stay as fallback for missing glyphs.
pub fn install_fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let weights: [(&str, &'static [u8]); 3] = [
        (
            "Inter-400",
            include_bytes!("../assets/fonts/Inter-400.ttf").as_slice(),
        ),
        (
            "Inter-500",
            include_bytes!("../assets/fonts/Inter-500.ttf").as_slice(),
        ),
        (
            "Inter-600",
            include_bytes!("../assets/fonts/Inter-600.ttf").as_slice(),
        ),
    ];
    for (name, bytes) in weights {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let mut fallback: Vec<String> = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // Key symbols (⌘ ⌥ ⌃ ⇧) are not in Inter or egui's fonts: read macOS's own symbol font at
    // runtime (not redistributed). Without it the shortcut still shows its key name.
    if let Ok(bytes) = std::fs::read(SYSTEM_SYMBOLS_FONT) {
        defs.font_data.insert(
            "system-symbols".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fallback.push("system-symbols".to_owned());
    }
    for (family, name) in [
        (FontFamily::Proportional, "Inter-400"),
        (medium(), "Inter-500"),
        (semibold(), "Inter-600"),
    ] {
        let mut list = vec![name.to_owned()];
        list.extend(fallback.iter().filter(|f| *f != name).cloned());
        defs.families.insert(family, list);
    }
    ctx.set_fonts(defs);
}

fn style_for(t: &Tokens) -> Style {
    let mut style = Style::default();
    let mut v = if t.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let control = CornerRadius::same(radius::CONTROL);
    let hairline = Stroke::new(BORDER_WIDTH, t.border);

    v.override_text_color = None;
    v.panel_fill = t.bg;
    v.window_fill = t.surface;
    v.window_stroke = hairline;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.window_corner_radius = CornerRadius::same(radius::CARD);
    v.menu_corner_radius = control;
    v.extreme_bg_color = t.surface;
    v.faint_bg_color = t.surface_alt;
    v.code_bg_color = t.surface_alt;
    v.hyperlink_color = t.accent;
    v.warn_fg_color = t.accent;
    v.error_fg_color = t.danger;
    v.selection.bg_fill = t.selection();
    v.selection.stroke = Stroke::new(BORDER_WIDTH, t.accent);
    v.text_cursor.stroke = Stroke::new(2.0, t.accent);
    v.text_cursor.blink = false;
    v.slider_trailing_fill = false;
    v.striped = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.surface;
    w.noninteractive.weak_bg_fill = t.surface;
    w.noninteractive.bg_stroke = hairline;
    w.noninteractive.fg_stroke = Stroke::new(BORDER_WIDTH, t.text);
    w.noninteractive.corner_radius = control;

    w.inactive.bg_fill = t.surface_alt;
    w.inactive.weak_bg_fill = t.surface_alt;
    w.inactive.bg_stroke = hairline;
    w.inactive.fg_stroke = Stroke::new(BORDER_WIDTH, t.text);
    w.inactive.corner_radius = control;

    w.hovered.bg_fill = t.hover_fill();
    w.hovered.weak_bg_fill = t.hover_fill();
    w.hovered.bg_stroke = Stroke::new(BORDER_WIDTH, t.text_muted);
    w.hovered.fg_stroke = Stroke::new(BORDER_WIDTH, t.text);
    w.hovered.corner_radius = control;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = t.border;
    w.active.weak_bg_fill = t.border;
    w.active.bg_stroke = Stroke::new(BORDER_WIDTH, t.text_muted);
    w.active.fg_stroke = Stroke::new(BORDER_WIDTH, t.text);
    w.active.corner_radius = control;
    w.active.expansion = 0.0;

    w.open.bg_fill = t.surface_alt;
    w.open.weak_bg_fill = t.surface_alt;
    w.open.bg_stroke = hairline;
    w.open.fg_stroke = Stroke::new(BORDER_WIDTH, t.text);
    w.open.corner_radius = control;

    style.visuals = v;
    style.spacing.item_spacing = vec2(space::S, space::S);
    style.spacing.button_padding = vec2(space::M, space::S - 1.0);
    style.spacing.interact_size = vec2(CONTROL_HEIGHT, CONTROL_HEIGHT);
    style.spacing.combo_width = CONTROL_WIDTH;
    style.spacing.text_edit_width = CONTROL_WIDTH;
    style.spacing.slider_width = CONTROL_WIDTH;
    style.spacing.window_margin = Margin::same(space::L as i8);
    style.spacing.menu_margin = Margin::same(space::S as i8);
    style.spacing.scroll.bar_width = 8.0;
    style.animation_time = 0.0;
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(size::SMALL, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(size::BODY, FontFamily::Proportional),
        ),
        (TextStyle::Button, FontId::new(size::BODY, medium())),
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
        assert_eq!(Tokens::LIGHT.accent, Color32::from_rgb(0xA9, 0x50, 0x2A));
        assert_eq!(Tokens::DARK.bg, Color32::from_rgb(0x1A, 0x18, 0x16));
        assert_ne!(Tokens::LIGHT.dark, Tokens::DARK.dark);
    }

    #[test]
    fn selection_is_accent_at_18_percent() {
        for t in [Tokens::LIGHT, Tokens::DARK] {
            let s = t.selection();
            assert_eq!(s.a(), 46);
            assert!((f32::from(s.a()) / 255.0 - 0.18).abs() < 0.005);
        }
    }

    #[test]
    fn text_is_readable() {
        for t in [Tokens::LIGHT, Tokens::DARK] {
            assert!(contrast(t.text, t.bg) >= 7.0);
            assert!(contrast(t.text_muted, t.surface) >= 4.5);
            assert!(contrast(t.accent_text, t.accent) >= 4.5);
            assert!(contrast(t.accent, t.bg) >= 3.0);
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
        assert_eq!(s.visuals.panel_fill, Tokens::DARK.bg);
        assert_eq!(s.visuals.window_shadow, Shadow::NONE);
    }
}
