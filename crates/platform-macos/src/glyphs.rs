//! Drawing of single characters with macOS's own text engine: colour emojis, and every symbol
//! or script that the app's fonts do not contain. The system picks the font.

use std::ffi::c_void;

use objc2_core_foundation::{CFMutableAttributedString, CFRange, CFRetained, CFString, CGFloat};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColor, CGColorSpace, CGContext, CGImageAlphaInfo,
};
use objc2_core_text::{
    CTFont, CTFontUIFontType, CTLine, kCTFontAttributeName, kCTForegroundColorAttributeName,
};

/// A drawn character.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphImage {
    pub width: usize,
    pub height: usize,
    /// Premultiplied RGBA, `width * height * 4` bytes, top row first.
    pub rgba: Vec<u8>,
    /// From the writing point (on the baseline) to the top-left corner, y downwards.
    pub left: f32,
    pub top: f32,
    /// How far the writing point moves.
    pub advance: f32,
    /// The image has its own colours (an emoji); otherwise it is white, to be tinted.
    pub color: bool,
}

/// Largest character drawn (px), so a wrong size never allocates a huge image.
const MAX_SIZE: f32 = 512.0;
/// Room around the typographic box (some symbols overflow it).
const PAD: usize = 2;

/// True for characters of the emoji blocks (shown as emojis even when Unicode lets them be
/// plain symbols, like 🗓).
pub fn is_pictograph(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF)
}

/// Draws `text` (one character as the user sees it) at `size` pixels.
pub fn draw(text: &str, size: f32) -> Option<GlyphImage> {
    if text.is_empty() || !(1.0..=MAX_SIZE).contains(&size) {
        return None;
    }
    let mut text = text.to_owned();
    // Emoji form rather than a black-and-white symbol.
    if text.chars().count() == 1 && text.chars().all(is_pictograph) {
        text.push('\u{FE0F}');
    }
    let line = line_of(&text, size)?;
    let (mut ascent, mut descent): (CGFloat, CGFloat) = (0.0, 0.0);
    // SAFETY: valid line and out-pointers.
    let advance = unsafe {
        line.typographic_bounds(&mut ascent, &mut descent, std::ptr::null_mut::<CGFloat>())
    };
    if advance < 0.5 {
        return None;
    }
    let up = ascent.ceil().max(0.0) as usize + PAD;
    let down = descent.ceil().max(0.0) as usize + PAD;
    let width = advance.ceil() as usize + 2 * PAD;
    let height = up + down;
    let mut rgba = vec![0u8; width * height * 4];
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: the buffer holds `height` rows of `width * 4` bytes and outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast::<c_void>(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    CGContext::set_text_position(Some(&context), PAD as CGFloat, down as CGFloat);
    // SAFETY: valid line and context.
    unsafe { line.draw(&context) };
    drop(context);
    if rgba.iter().all(|b| *b == 0) {
        return None;
    }
    // The text is drawn in white: any other colour comes from the emoji itself.
    let color = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|[r, g, b, a]| r.abs_diff(*a) > 2 || g.abs_diff(*a) > 2 || b.abs_diff(*a) > 2);
    Some(GlyphImage {
        width,
        height,
        rgba,
        left: -(PAD as f32),
        top: -(up as f32),
        advance: advance as f32,
        color,
    })
}

/// `text` laid out in the system font (with the system's own choice of fallback fonts), white.
fn line_of(text: &str, size: f32) -> Option<CFRetained<CTLine>> {
    let string = CFString::from_str(text);
    // SAFETY: valid font type and size; a null language means the user's.
    let font = unsafe {
        CTFont::new_ui_font_for_language(CTFontUIFontType::System, f64::from(size), None)
    }?;
    let white = CGColor::new_generic_rgb(1.0, 1.0, 1.0, 1.0);
    let attributed = CFMutableAttributedString::new(None, 0)?;
    let all = CFRange {
        location: 0,
        length: 0,
    };
    // SAFETY: the string is valid; the attributes have the types their keys expect.
    unsafe {
        CFMutableAttributedString::replace_string(Some(&attributed), all, Some(&string));
        let whole = CFRange {
            location: 0,
            length: string.length(),
        };
        CFMutableAttributedString::set_attribute(
            Some(&attributed),
            whole,
            Some(kCTFontAttributeName),
            Some(font.as_ref()),
        );
        CFMutableAttributedString::set_attribute(
            Some(&attributed),
            whole,
            Some(kCTForegroundColorAttributeName),
            Some(white.as_ref()),
        );
        Some(CTLine::with_attributed_string(&attributed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emojis_come_in_colour() {
        for emoji in ["📌", "🎬", "✅", "🗓", "👩‍🏫", "🇫🇷", "1️⃣"] {
            let g = draw(emoji, 32.0).expect(emoji);
            assert!(g.color, "{emoji}");
            assert!(
                g.advance > 20.0 && g.advance < 60.0,
                "{emoji} {}",
                g.advance
            );
            assert_eq!(g.rgba.len(), g.width * g.height * 4);
        }
    }

    #[test]
    fn symbols_are_white_and_tinted_later() {
        for symbol in ["→", "≥", "∑", "漢", "ع"] {
            assert!(!draw(symbol, 32.0).expect(symbol).color, "{symbol}");
        }
    }

    #[test]
    fn nothing_is_drawn_for_nothing() {
        assert!(draw("", 32.0).is_none());
        assert!(draw("😀", 0.0).is_none());
        assert!(draw("😀", 1e9).is_none());
        assert!(draw("\u{200B}", 32.0).is_none());
    }
}
