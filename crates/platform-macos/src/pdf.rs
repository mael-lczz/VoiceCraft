//! PDF documents written with macOS's own text engine: every character prints (emojis in
//! colour, any script), the text stays selectable, and the app's fonts are embedded.

use objc2_core_foundation::{
    CFAttributedString, CFData, CFDictionary, CFIndex, CFMutableAttributedString, CFMutableData,
    CFRange, CFRetained, CFString, CFType, CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGColor, CGContext, CGDataConsumer, CGPDFContextBeginPage, CGPDFContextClose,
    CGPDFContextCreate, CGPDFContextEndPage, kCGPDFContextTitle,
};
use objc2_core_text::{
    CTFont, CTFontManagerCreateFontDescriptorFromData, CTFontUIFontType, CTLine, CTTypesetter,
    kCTFontAttributeName, kCTForegroundColorAttributeName,
};

/// A4, in points.
const PAGE: CGSize = CGSize {
    width: 595.0,
    height: 842.0,
};
const MARGIN: f64 = 51.0;
/// Baseline of the page number, from the top.
const PAGE_NUMBER_Y: f64 = 36.0;
const LINE_SPACING: f64 = 1.28;
const CELL_PAD: f64 = 6.0;

/// Typefaces of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular,
    Bold,
    Italic,
    Serif,
    Mono,
}

/// Font files embedded in the document.
#[derive(Debug, Clone, Copy)]
pub struct FontFiles<'a> {
    pub regular: &'a [u8],
    pub bold: &'a [u8],
    pub serif: &'a [u8],
}

/// Grey level of a text: 0 black, 1 white.
pub const BLACK: f64 = 0.08;
pub const GREY: f64 = 0.45;

/// A piece of text in one style.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub text: String,
    pub face: Face,
    pub size: f64,
    pub grey: f64,
    pub strike: bool,
}

/// Something printed in the document, from top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Paragraph {
        runs: Vec<Run>,
        /// Left margin of the text; the marker (bullet, number) sits before it.
        indent: f64,
        marker: Option<Run>,
        /// A vertical bar on the left (quotes).
        bar: bool,
    },
    /// A horizontal line.
    Rule,
    Space(f64),
    /// Rows of cells; the first one on a grey background when `header`.
    Table {
        header: bool,
        rows: Vec<Vec<Vec<Run>>>,
    },
}

struct Fonts {
    files: Vec<(Face, CFRetained<objc2_core_text::CTFontDescriptor>)>,
}

impl Fonts {
    fn load(files: &FontFiles<'_>) -> Option<Self> {
        let load = |bytes: &[u8]| {
            let data = CFData::from_bytes(bytes);
            // SAFETY: valid font data.
            unsafe { CTFontManagerCreateFontDescriptorFromData(&data) }
        };
        Some(Self {
            files: vec![
                (Face::Regular, load(files.regular)?),
                (Face::Bold, load(files.bold)?),
                (Face::Serif, load(files.serif)?),
            ],
        })
    }

    fn font(&self, face: Face, size: f64) -> Option<CFRetained<CTFont>> {
        // The italic is the regular face, slanted.
        let slant = CGAffineTransform {
            a: 1.0,
            b: 0.0,
            c: 0.2,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        };
        let (file, matrix) = match face {
            Face::Italic => (Face::Regular, &raw const slant),
            other => (other, std::ptr::null()),
        };
        if let Some((_, descriptor)) = self.files.iter().find(|(f, _)| *f == file) {
            // SAFETY: valid descriptor; the matrix is null (none) or a live local.
            return Some(unsafe { CTFont::with_font_descriptor(descriptor, size, matrix) });
        }
        // SAFETY: valid font type and size.
        unsafe { CTFont::new_ui_font_for_language(CTFontUIFontType::UserFixedPitch, size, None) }
    }
}

fn length(s: &CFAttributedString) -> CFIndex {
    s.length()
}

/// The runs as one attributed string (UTF-16 ranges).
fn attributed(fonts: &Fonts, runs: &[Run]) -> Option<CFRetained<CFMutableAttributedString>> {
    let out = CFMutableAttributedString::new(None, 0)?;
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        let font = fonts.font(run.face, run.size)?;
        let color = CGColor::new_generic_gray(run.grey, 1.0);
        let text = CFString::from_str(&run.text);
        let start = length(&out);
        // SAFETY: ranges lie inside the string; the attributes have the types of their keys.
        unsafe {
            CFMutableAttributedString::replace_string(
                Some(&out),
                CFRange {
                    location: start,
                    length: 0,
                },
                Some(&text),
            );
            let range = CFRange {
                location: start,
                length: text.length(),
            };
            CFMutableAttributedString::set_attribute(
                Some(&out),
                range,
                Some(kCTFontAttributeName),
                Some(font.as_ref()),
            );
            CFMutableAttributedString::set_attribute(
                Some(&out),
                range,
                Some(kCTForegroundColorAttributeName),
                Some(color.as_ref()),
            );
        }
    }
    Some(out)
}

/// One laid-out line.
struct Line {
    line: CFRetained<CTLine>,
    ascent: f64,
    height: f64,
    width: f64,
    /// Struck parts: (start, end) from the left.
    strikes: Vec<(f64, f64)>,
}

fn measure(line: CFRetained<CTLine>) -> Line {
    let (mut ascent, mut descent, mut leading): (CGFloat, CGFloat, CGFloat) = (0.0, 0.0, 0.0);
    // SAFETY: valid line and out-pointers.
    let width = unsafe { line.typographic_bounds(&mut ascent, &mut descent, &mut leading) };
    Line {
        line,
        ascent,
        height: (ascent + descent) * LINE_SPACING,
        width,
        strikes: Vec::new(),
    }
}

/// Breaks `runs` into lines at most `width` wide.
fn lines(fonts: &Fonts, runs: &[Run], width: f64) -> Vec<Line> {
    let Some(text) = attributed(fonts, runs) else {
        return Vec::new();
    };
    let total = length(&text);
    if total == 0 {
        return Vec::new();
    }
    // UTF-16 ranges of the struck runs.
    let mut struck = Vec::new();
    let mut at: CFIndex = 0;
    for run in runs {
        let len = CFIndex::try_from(run.text.encode_utf16().count()).unwrap_or(0);
        if run.strike {
            struck.push((at, at + len));
        }
        at += len;
    }
    let mut out = Vec::new();
    // SAFETY: the typesetter only reads the string; every range lies inside it.
    unsafe {
        let typesetter = CTTypesetter::with_attributed_string(&text);
        let mut start: CFIndex = 0;
        while start < total {
            let count = typesetter.suggest_line_break(start, width.max(10.0)).max(1);
            let line = typesetter.line(CFRange {
                location: start,
                length: count,
            });
            let mut line = measure(line);
            for (a, b) in &struck {
                let (a, b) = ((*a).max(start), (*b).min(start + count));
                if a < b {
                    let x0 = line.line.offset_for_string_index(a, std::ptr::null_mut());
                    let x1 = line.line.offset_for_string_index(b, std::ptr::null_mut());
                    line.strikes.push((x0, x1));
                }
            }
            out.push(line);
            start += count;
        }
    }
    out
}

struct Writer<'a> {
    fonts: &'a Fonts,
    context: CFRetained<CGContext>,
    /// Distance of the pen from the top of the page.
    y: f64,
    page: usize,
}

impl Writer<'_> {
    fn begin_page(&mut self) {
        // SAFETY: valid PDF context, no page info.
        unsafe { CGPDFContextBeginPage(Some(&self.context), None) };
        self.page += 1;
        self.y = MARGIN;
        let number = Run {
            text: self.page.to_string(),
            face: Face::Regular,
            size: 8.0,
            grey: GREY,
            strike: false,
        };
        if let Some(line) = lines(self.fonts, &[number], 100.0).into_iter().next() {
            let x = PAGE.width - MARGIN - line.width;
            self.text(&line, x, PAGE_NUMBER_Y);
        }
    }

    fn end_page(&self) {
        CGPDFContextEndPage(Some(&self.context));
    }

    /// Starts a new page when `height` does not fit in this one.
    fn room(&mut self, height: f64) {
        if self.y + height > PAGE.height - MARGIN && self.y > MARGIN {
            self.end_page();
            self.begin_page();
        }
    }

    /// Draws `line` with its baseline at `baseline` from the top.
    fn text(&self, line: &Line, x: f64, baseline: f64) {
        let c = Some(&*self.context);
        CGContext::set_text_position(c, x, PAGE.height - baseline);
        // SAFETY: valid line and context.
        unsafe { line.line.draw(&self.context) };
        for (a, b) in &line.strikes {
            self.rect(x + a, baseline - line.ascent * 0.33, b - a, 0.7, GREY);
        }
    }

    /// Fills a rectangle (top-left corner, from the top of the page).
    fn rect(&self, x: f64, y: f64, w: f64, h: f64, grey: f64) {
        let c = Some(&*self.context);
        CGContext::set_gray_fill_color(c, grey, 1.0);
        CGContext::fill_rect(
            c,
            CGRect::new(CGPoint::new(x, PAGE.height - y - h), CGSize::new(w, h)),
        );
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Space(h) => {
                if self.y > MARGIN {
                    self.y += h;
                }
            }
            Item::Rule => {
                self.room(14.0);
                self.rect(MARGIN, self.y + 6.0, PAGE.width - 2.0 * MARGIN, 0.6, 0.8);
                self.y += 14.0;
            }
            Item::Paragraph {
                runs,
                indent,
                marker,
                bar,
            } => {
                let x = MARGIN + indent;
                let all = lines(self.fonts, runs, PAGE.width - MARGIN - x);
                // A title is not left alone at the bottom of a page.
                let big = runs.iter().any(|r| r.size > 10.5);
                let mut first = true;
                for line in all {
                    let keep = if big { line.height + 40.0 } else { line.height };
                    self.room(keep);
                    let baseline = self.y + line.ascent;
                    if first
                        && let Some(marker) = marker
                        && let Some(mark) =
                            lines(self.fonts, std::slice::from_ref(marker), 100.0).first()
                    {
                        self.text(mark, x - mark.width - 5.0, baseline);
                    }
                    if *bar {
                        self.rect(x - 10.0, self.y, 1.6, line.height, 0.7);
                    }
                    self.text(&line, x, baseline);
                    self.y += line.height;
                    first = false;
                }
            }
            Item::Table { header, rows } => self.table(*header, rows),
        }
    }

    fn table(&mut self, header: bool, rows: &[Vec<Vec<Run>>]) {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let available = PAGE.width - 2.0 * MARGIN;
        let wanted: Vec<f64> = (0..columns)
            .map(|c| {
                rows.iter()
                    .filter_map(|r| r.get(c))
                    .flat_map(|cell| lines(self.fonts, cell, 10_000.0))
                    .map(|l| l.width)
                    .fold(20.0, f64::max)
                    + 2.0 * CELL_PAD
                    + 2.0
            })
            .collect();
        let widths = fit_columns(&wanted, available);
        for (index, row) in rows.iter().enumerate() {
            let cells: Vec<Vec<Line>> = (0..columns)
                .map(|c| {
                    row.get(c).map_or_else(Vec::new, |cell| {
                        lines(self.fonts, cell, widths[c] - 2.0 * CELL_PAD)
                    })
                })
                .collect();
            let height = cells
                .iter()
                .map(|lines| lines.iter().map(|l| l.height).sum::<f64>())
                .fold(8.0, f64::max)
                + 2.0 * CELL_PAD;
            self.room(height);
            if index == 0 && header {
                self.rect(MARGIN, self.y, available, height, 0.94);
            }
            let mut x = MARGIN;
            for (cell, width) in cells.iter().zip(&widths) {
                let mut y = self.y + CELL_PAD;
                for line in cell {
                    self.text(line, x + CELL_PAD, y + line.ascent);
                    y += line.height;
                }
                self.rect(x, self.y, 0.5, height, 0.8);
                x += width;
            }
            self.rect(MARGIN + available, self.y, 0.5, height, 0.8);
            self.rect(MARGIN, self.y, available, 0.5, 0.8);
            self.y += height;
            self.rect(MARGIN, self.y, available, 0.5, 0.8);
        }
    }
}

/// Column widths that fill `available`: narrow columns keep what they ask for, the wide ones
/// share the rest.
fn fit_columns(wanted: &[f64], available: f64) -> Vec<f64> {
    let total: f64 = wanted.iter().sum();
    let count = wanted.len() as f64;
    if total <= available {
        return wanted
            .iter()
            .map(|w| w + (available - total) / count)
            .collect();
    }
    let fair = available / count;
    let narrow: f64 = wanted.iter().filter(|w| **w <= fair).sum();
    let wide: f64 = wanted.iter().filter(|w| **w > fair).sum();
    wanted
        .iter()
        .map(|w| {
            if *w <= fair {
                *w
            } else {
                (available - narrow) * w / wide
            }
        })
        .collect()
}

/// Writes `items` as an A4 document. `None` when macOS refuses (never seen).
pub fn render(title: &str, files: &FontFiles<'_>, items: &[Item]) -> Option<Vec<u8>> {
    let fonts = Fonts::load(files)?;
    let data = CFMutableData::new(None, 0)?;
    let consumer = CGDataConsumer::with_cf_data(Some(&data))?;
    let media = CGRect::new(CGPoint::new(0.0, 0.0), PAGE);
    let title = CFString::from_str(title);
    // SAFETY: reading an immutable framework constant.
    let key: &CFString = unsafe { kCGPDFContextTitle };
    let info = CFDictionary::<CFString, CFType>::from_slices(&[key], &[title.as_ref()]);
    // SAFETY: valid consumer and media box; the dictionary has the documented types.
    let context = unsafe { CGPDFContextCreate(Some(&consumer), &media, Some(info.as_opaque())) }?;
    let mut writer = Writer {
        fonts: &fonts,
        context: context.clone(),
        y: 0.0,
        page: 0,
    };
    writer.begin_page();
    for item in items {
        writer.item(item);
    }
    writer.end_page();
    CGPDFContextClose(Some(&context));
    drop(writer);
    drop(context);
    Some(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::fit_columns;

    #[test]
    fn columns_fill_the_page() {
        assert_eq!(fit_columns(&[50.0, 50.0], 200.0), vec![100.0, 100.0]);
        let w = fit_columns(&[40.0, 800.0, 400.0], 400.0);
        assert!((w.iter().sum::<f64>() - 400.0).abs() < 0.01);
        assert!(w[0] == 40.0 && w[1] > w[2]);
    }
}
