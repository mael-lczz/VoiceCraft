//! A small Markdown renderer for AI answers, summaries and notes: headings, bullet, numbered and
//! check lists (nested by indentation), quotes, rules, tables, code blocks, and inline **bold**,
//! *italic*, ~~struck~~, `code` and links. Anything else is shown as plain text, so nothing is
//! ever lost.

use std::borrow::Cow;
use std::ops::Range;

use egui::text::{LayoutJob, TextFormat};
use egui::{FontFamily, FontId, Stroke, Ui, vec2};

use crate::theme::{self, Tokens, size, space};

/// One line of Markdown, classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block<'a> {
    Heading(usize, &'a str),
    /// Bullet item: indentation level, text.
    Bullet(usize, &'a str),
    /// Numbered item: indentation level, number as written, text.
    Numbered(usize, &'a str, &'a str),
    /// Check list item: indentation level, done, text.
    Task(usize, bool, &'a str),
    Quote(&'a str),
    Rule,
    Blank,
    Text(&'a str),
}

/// Indentation level of a line (two spaces or a tab per level).
pub fn indent_level(line: &str) -> usize {
    let spaces: usize = line
        .chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum();
    spaces / 2
}

/// `[ ] text` / `[x] text` after a bullet.
fn task(text: &str) -> Option<(bool, &str)> {
    let rest = text.strip_prefix('[')?;
    let done = match rest.chars().next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let after = rest[1..].strip_prefix(']')?;
    (after.is_empty() || after.starts_with(' ')).then(|| (done, after.trim_start()))
}

/// Classifies one line.
pub fn classify(line: &str) -> Block<'_> {
    let trimmed = line.trim_start();
    let level = indent_level(line);
    let text = trimmed.trim_end();
    if text.is_empty() {
        return Block::Blank;
    }
    let hashes = text.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && text[hashes..].starts_with(' ') {
        return Block::Heading(hashes, text[hashes..].trim());
    }
    if text.len() >= 3
        && text
            .chars()
            .all(|c| c == '-' || c == '*' || c == '_' || c == ' ')
    {
        let marks = text.chars().filter(|c| !c.is_whitespace()).count();
        if marks >= 3 {
            return Block::Rule;
        }
    }
    for bullet in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = text.strip_prefix(bullet) {
            let rest = rest.trim_start();
            return match task(rest) {
                Some((done, item)) => Block::Task(level, done, item),
                None => Block::Bullet(level, rest),
            };
        }
    }
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && digits <= 3 {
        let rest = &text[digits..];
        if let Some(after) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Block::Numbered(level, &text[..digits], after.trim_start());
        }
    }
    if let Some(rest) = text.strip_prefix('>') {
        return Block::Quote(rest.trim_start());
    }
    Block::Text(text)
}

/// A part of a Markdown text: one line, or lines that go together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Element<'a> {
    Line(Block<'a>),
    Code(Vec<&'a str>),
    /// Rows of cells; the first one is the header when `header`.
    Table {
        header: bool,
        rows: Vec<Vec<&'a str>>,
    },
}

/// Backticks (or tildes) that open or close a code block, and the language after them.
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let text = line.trim();
    let mark = text.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let count = text.chars().take_while(|c| *c == mark).count();
    let info = text[count..].trim();
    (count >= 3 && !info.contains('`')).then_some((mark, count, info))
}

/// Cells of a table line (`| a | b |`).
fn cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.trim().strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut out = Vec::new();
    let (mut start, mut escaped) = (0, false);
    for (i, c) in inner.char_indices() {
        if c == '|' && !escaped {
            out.push(inner[start..i].trim());
            start = i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    out.push(inner[start..].trim());
    Some(out)
}

/// `|---|:--:|`: the line between a table's header and its rows.
fn is_table_rule(cells: &[&str]) -> bool {
    cells
        .iter()
        .all(|c| c.contains('-') && c.trim_matches(':').chars().all(|x| x == '-'))
}

/// Splits a text into its parts. A `markdown` code fence around (part of) the text, which some
/// AI models add, is ignored: its content is shown as Markdown.
pub fn elements(text: &str) -> Vec<Element<'_>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut transparent: Option<(char, usize)> = None;
    let mut i = 0;
    while let Some(line) = lines.get(i) {
        i += 1;
        if let Some((mark, count, info)) = fence(line) {
            if transparent.is_some_and(|(m, n)| m == mark && count >= n) && info.is_empty() {
                transparent = None;
                continue;
            }
            if transparent.is_none() && matches!(info.to_lowercase().as_str(), "markdown" | "md") {
                transparent = Some((mark, count));
                continue;
            }
            let closes = |l: &str| {
                fence(l).is_some_and(|(m, n, rest)| m == mark && n >= count && rest.is_empty())
            };
            let end = (i..lines.len())
                .find(|j| closes(lines[*j]))
                .unwrap_or(lines.len());
            out.push(Element::Code(lines[i..end].to_vec()));
            i = end + 1;
            continue;
        }
        if cells(line).is_some_and(|c| c.len() > 1) {
            let first = i - 1;
            let end = (first..lines.len())
                .find(|j| cells(lines[*j]).is_none())
                .unwrap_or(lines.len());
            let mut rows: Vec<Vec<&str>> =
                lines[first..end].iter().filter_map(|l| cells(l)).collect();
            let header = rows.get(1).is_some_and(|r| is_table_rule(r));
            rows.retain(|r| !is_table_rule(r));
            out.push(Element::Table { header, rows });
            i = end;
            continue;
        }
        out.push(Element::Line(classify(line)));
    }
    out
}

/// Inline style of a piece of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
}

/// A piece of inline text: its bytes, its style, and whether it is Markdown punctuation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
    pub marker: bool,
}

/// Cuts inline text into styled pieces, Markdown punctuation apart (`**bold**`, `__bold__`,
/// `*italic*`, `_italic_`, `~~struck~~`, `` `code` ``, `[text](link)`, `\\*`). Unclosed markers
/// are text. The pieces cover the whole text, in order.
pub fn spans(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut style = Style::default();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|(_, c)| *c);
    let byte = |i: usize| chars.get(i).map_or(text.len(), |(b, _)| *b);
    let closes = |from: usize, marker: &[char]| -> bool {
        (from..chars.len()).any(|j| {
            marker.iter().enumerate().all(|(k, m)| at(j + k) == Some(*m))
                // Not in the middle of a longer marker (the `*` of a `**`).
                && (marker.len() > 1
                    || (at(j + 1) != Some(marker[0]) && (j == from || at(j - 1) != Some(marker[0]))))
        })
    };
    let push = |out: &mut Vec<Span>, range: Range<usize>, style: Style, marker: bool| {
        if range.is_empty() {
            return;
        }
        if let Some(last) = out.last_mut()
            && last.style == style
            && last.marker == marker
            && last.range.end == range.start
        {
            last.range.end = range.end;
            return;
        }
        out.push(Span {
            range,
            style,
            marker,
        });
    };
    // End of the link target being skipped, when inside a link's text: (text end, target end).
    let mut link: Option<(usize, usize)> = None;
    let mut i = 0;
    while let Some(c) = at(i) {
        if let Some((text_end, target_end)) = link
            && i == text_end
        {
            push(&mut out, byte(i)..byte(target_end), style, true);
            i = target_end;
            link = None;
            continue;
        }
        if c == '`' && (style.code || closes(i + 1, &['`'])) {
            style.code = !style.code;
            push(&mut out, byte(i)..byte(i + 1), style, true);
            i += 1;
            continue;
        }
        if style.code {
            push(&mut out, byte(i)..byte(i + 1), style, false);
            i += 1;
            continue;
        }
        if c == '\\' && at(i + 1).is_some_and(|n| n.is_ascii_punctuation()) {
            push(&mut out, byte(i)..byte(i + 1), style, true);
            push(&mut out, byte(i + 1)..byte(i + 2), style, false);
            i += 2;
            continue;
        }
        if c == '~' && at(i + 1) == Some('~') && (style.strike || closes(i + 2, &['~', '~'])) {
            style.strike = !style.strike;
            push(&mut out, byte(i)..byte(i + 2), style, true);
            i += 2;
            continue;
        }
        if c == '[' && link.is_none() {
            let close = (i + 1..chars.len()).find(|j| at(*j) == Some(']'));
            if let Some(close) = close.filter(|j| *j > i + 1 && at(j + 1) == Some('('))
                && let Some(end) = (close + 2..chars.len()).find(|j| at(*j) == Some(')'))
            {
                push(&mut out, byte(i)..byte(i + 1), style, true);
                link = Some((close, end + 1));
                i += 1;
                continue;
            }
        }
        if c == '*' || c == '_' {
            let double = at(i + 1) == Some(c);
            // `_` inside a word (snake_case) is not a marker.
            let in_word = c == '_'
                && i > 0
                && at(i - 1).is_some_and(char::is_alphanumeric)
                && at(i + if double { 2 } else { 1 }).is_some_and(char::is_alphanumeric);
            if !in_word {
                if double && (style.bold || closes(i + 2, &[c, c])) {
                    style.bold = !style.bold;
                    push(&mut out, byte(i)..byte(i + 2), style, true);
                    i += 2;
                    continue;
                }
                let next_is_space = at(i + 1).is_none_or(char::is_whitespace);
                if !double && (style.italic || (!next_is_space && closes(i + 1, &[c]))) {
                    style.italic = !style.italic;
                    push(&mut out, byte(i)..byte(i + 1), style, true);
                    i += 1;
                    continue;
                }
            }
        }
        push(&mut out, byte(i)..byte(i + 1), style, false);
        i += 1;
    }
    out
}

/// Line breaks, entities and simple formulas written by AI models, as plain characters.
fn plain(text: &str) -> Cow<'_, str> {
    if !text.contains(['<', '&', '$', '\\']) {
        return Cow::Borrowed(text);
    }
    let mut out = text.to_owned();
    for (from, to) in [
        ("<br>", "\n"),
        ("<br/>", "\n"),
        ("<br />", "\n"),
        ("&nbsp;", "\u{a0}"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ] {
        out = out.replace(from, to);
    }
    for (open, close) in [("$", "$"), ("\\(", "\\)")] {
        out = plain_formulas(&out, open, close);
    }
    Cow::Owned(out)
}

/// Replaces `$\rightarrow$`-like formulas made of known symbols; others are left as they are.
fn plain_formulas(text: &str, open: &str, close: &str) -> String {
    const SYMBOLS: [(&str, &str); 26] = [
        ("\\longrightarrow", "⟶"),
        ("\\leftrightarrow", "↔"),
        ("\\Rightarrow", "⇒"),
        ("\\rightarrow", "→"),
        ("\\leftarrow", "←"),
        ("\\approx", "≈"),
        ("\\times", "×"),
        ("\\infty", "∞"),
        ("\\Delta", "Δ"),
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\cdot", "·"),
        ("\\div", "÷"),
        ("\\geq", "≥"),
        ("\\leq", "≤"),
        ("\\neq", "≠"),
        ("\\sum", "∑"),
        ("\\sqrt", "√"),
        ("\\ge", "≥"),
        ("\\le", "≤"),
        ("\\pm", "±"),
        ("\\pi", "π"),
        ("\\to", "→"),
        ("\\%", "%"),
        ("^2", "²"),
        ("^3", "³"),
    ];
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        let inner_at = start + open.len();
        let Some(len) = rest[inner_at..].find(close) else {
            break;
        };
        let inner = &rest[inner_at..inner_at + len];
        let mut formula = inner.to_owned();
        for (from, to) in SYMBOLS {
            formula = formula.replace(from, to);
        }
        let known = formula != inner && !formula.contains(['\\', '{', '^']);
        if known {
            out.push_str(&rest[..start]);
            out.push_str(formula.trim());
            rest = &rest[inner_at + len + close.len()..];
        } else {
            // Not a formula we know (an amount in dollars…): keep it.
            out.push_str(&rest[..inner_at]);
            rest = &rest[inner_at..];
        }
    }
    out.push_str(rest);
    out
}

/// Splits inline text into styled pieces, without the Markdown punctuation.
pub fn inline(text: &str) -> Vec<(String, Style)> {
    let text = plain(text);
    let mut out: Vec<(String, Style)> = Vec::new();
    for span in spans(&text) {
        if span.marker {
            continue;
        }
        let piece = &text[span.range];
        match out.last_mut() {
            Some((last, style)) if *style == span.style => last.push_str(piece),
            _ => out.push((piece.to_owned(), span.style)),
        }
    }
    out
}

/// Text format of a styled piece.
pub fn format_of(t: &Tokens, style: Style, font_size: f32, base: &FontFamily) -> TextFormat {
    let family = if style.code {
        FontFamily::Monospace
    } else if style.bold {
        theme::bold()
    } else {
        base.clone()
    };
    let size = if style.code {
        font_size - 1.5
    } else {
        font_size
    };
    TextFormat {
        font_id: FontId::new(size, family),
        color: t.ink,
        italics: style.italic,
        strikethrough: if style.strike {
            Stroke::new(1.0, t.muted)
        } else {
            Stroke::NONE
        },
        background: if style.code {
            t.surface_alt
        } else {
            egui::Color32::TRANSPARENT
        },
        ..Default::default()
    }
}

fn inline_job(t: &Tokens, text: &str, font_size: f32, base: FontFamily, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (piece, style) in inline(text) {
        job.append(&piece, 0.0, format_of(t, style, font_size, &base));
    }
    job.wrap.max_width = wrap;
    job
}

/// A code block: fixed-width text on a soft background.
fn code_block(ui: &mut Ui, t: &Tokens, lines: &[&str]) {
    egui::Frame::new()
        .fill(t.surface_alt)
        .corner_radius(10)
        .inner_margin(egui::Margin::same(space::S as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(lines.join("\n"))
                        .font(FontId::new(size::BODY - 1.5, FontFamily::Monospace))
                        .color(t.ink),
                )
                .wrap(),
            );
        });
}

/// Width of each column: what its content asks for, shrunk in proportion to fit.
fn column_widths(wanted: &[f32], available: f32) -> Vec<f32> {
    let total: f32 = wanted.iter().sum();
    if total <= available || wanted.is_empty() {
        // Room left: shared so that the table fills the width.
        let extra = (available - total).max(0.0) / wanted.len().max(1) as f32;
        return wanted.iter().map(|w| w + extra).collect();
    }
    // Narrow columns keep their width; the wide ones share what is left.
    let fair = available / wanted.len() as f32;
    let narrow: f32 = wanted.iter().filter(|w| **w <= fair).sum();
    let wide: f32 = wanted.iter().filter(|w| **w > fair).sum();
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

/// Inner margin of table cells.
const CELL_PAD: egui::Vec2 = vec2(10.0, 7.0);

/// A table with wrapped cells; the header row is bold on a soft background.
fn table(ui: &mut Ui, t: &Tokens, header: bool, rows: &[Vec<&str>]) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return;
    }
    let available = ui.available_width();
    let job = |text: &str, head: bool, wrap: f32| {
        let base = if head {
            theme::bold()
        } else {
            FontFamily::Proportional
        };
        inline_job(t, text, size::BODY - 0.5, base, wrap)
    };
    let cell = |row: usize, col: usize| rows[row].get(col).copied().unwrap_or("");
    let wanted: Vec<f32> = (0..columns)
        .map(|c| {
            (0..rows.len())
                .map(|r| {
                    let job = job(cell(r, c), header && r == 0, f32::INFINITY);
                    ui.fonts_mut(|f| f.layout_job(job)).size().x
                })
                .fold(24.0, f32::max)
                + 2.0 * CELL_PAD.x
                + 2.0
        })
        .collect();
    let widths = column_widths(&wanted, available);
    let galleys: Vec<Vec<std::sync::Arc<egui::Galley>>> = (0..rows.len())
        .map(|r| {
            (0..columns)
                .map(|c| {
                    let wrap = (widths[c] - 2.0 * CELL_PAD.x).max(20.0);
                    let job = job(cell(r, c), header && r == 0, wrap);
                    ui.fonts_mut(|f| f.layout_job(job))
                })
                .collect()
        })
        .collect();
    let heights: Vec<f32> = galleys
        .iter()
        .map(|row| row.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * CELL_PAD.y)
        .collect();
    let (rect, _) =
        ui.allocate_exact_size(vec2(available, heights.iter().sum()), egui::Sense::hover());
    let line = Stroke::new(1.0, t.line);
    let mut y = rect.top();
    for (r, row) in galleys.into_iter().enumerate() {
        let row_rect =
            egui::Rect::from_min_size(egui::pos2(rect.left(), y), vec2(rect.width(), heights[r]));
        if r == 0 && header {
            let round = egui::CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            };
            ui.painter().rect_filled(row_rect, round, t.surface_alt);
        }
        if r > 0 {
            ui.painter().hline(rect.x_range(), y, line);
        }
        let mut x = rect.left();
        for (c, galley) in row.into_iter().enumerate() {
            // A label, so the text can be selected and read by VoiceOver.
            let at = egui::Rect::from_min_size(
                egui::pos2(x, y) + CELL_PAD,
                vec2(widths[c] - 2.0 * CELL_PAD.x, heights[r] - 2.0 * CELL_PAD.y),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(at)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.add(egui::Label::new(galley));
            x += widths[c];
            if c + 1 < columns {
                ui.painter().vline(x, row_rect.y_range(), line);
            }
        }
        y += heights[r];
    }
    ui.painter()
        .rect_stroke(rect, 10, line, egui::StrokeKind::Inside);
}

/// A label that always wraps at the available width (in a horizontal row too: egui's default
/// there is to extend past the edge, which pushed long list items out of their card).
fn wrapped(job: LayoutJob) -> egui::Label {
    egui::Label::new(job).wrap()
}

/// Draws Markdown text.
pub fn show(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.spacing_mut().item_spacing.y = space::XS;
    let body = FontFamily::Proportional;
    let mut first = true;
    let mut previous_blank = false;
    for element in elements(text) {
        let width = ui.available_width();
        let block = match element {
            Element::Line(block) => block,
            Element::Code(lines) => {
                code_block(ui, t, &lines);
                (first, previous_blank) = (false, false);
                continue;
            }
            Element::Table { header, rows } => {
                ui.add_space(space::XS);
                table(ui, t, header, &rows);
                ui.add_space(space::XS);
                (first, previous_blank) = (false, false);
                continue;
            }
        };
        match block {
            Block::Blank => {
                if !previous_blank && !first {
                    ui.add_space(space::XS);
                }
                previous_blank = true;
                continue;
            }
            Block::Heading(level, title) => {
                if !first {
                    ui.add_space(space::S);
                }
                let (font_size, family) = match level {
                    1 => (size::DISPLAY, theme::serif()),
                    2 => (size::TITLE + 2.0, theme::serif()),
                    _ => (size::HEADING, theme::semibold()),
                };
                // A title is already set apart: bold inside it would only change its typeface.
                let mut job = inline_job(t, title, font_size, family.clone(), width);
                for section in &mut job.sections {
                    if section.format.font_id.family == theme::bold() {
                        section.format.font_id.family = family.clone();
                    }
                }
                ui.add(wrapped(job));
            }
            Block::Bullet(level, item)
            | Block::Numbered(level, _, item)
            | Block::Task(level, _, item) => {
                let marker = match block {
                    Block::Numbered(_, n, _) => format!("{n}."),
                    Block::Task(_, done, _) => if done { "☑" } else { "☐" }.to_owned(),
                    _ => if level == 0 { "•" } else { "◦" }.to_owned(),
                };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S;
                    ui.add_space(level as f32 * space::L);
                    let mark_w = 18.0;
                    ui.allocate_ui_with_layout(
                        vec2(mark_w, size::BODY + 4.0),
                        egui::Layout::right_to_left(egui::Align::Min),
                        |ui| {
                            ui.label(egui::RichText::new(marker).size(size::BODY).color(t.violet));
                        },
                    );
                    let w = ui.available_width();
                    ui.add(wrapped(inline_job(t, item, size::BODY, body.clone(), w)));
                });
            }
            Block::Quote(quote) => {
                ui.horizontal_top(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(3.0, size::BODY + 6.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, t.violet);
                    let w = ui.available_width();
                    let mut job = inline_job(t, quote, size::BODY, body.clone(), w);
                    for section in &mut job.sections {
                        section.format.color = t.muted;
                    }
                    ui.add(wrapped(job));
                });
            }
            Block::Rule => {
                ui.add_space(space::XS);
                let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), egui::Sense::hover());
                ui.painter()
                    .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.line));
                ui.add_space(space::XS);
            }
            Block::Text(para) => {
                ui.add(wrapped(inline_job(
                    t,
                    para,
                    size::BODY,
                    body.clone(),
                    width,
                )));
            }
        }
        first = false;
        previous_blank = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_classified() {
        assert_eq!(
            classify("## Vue d'ensemble"),
            Block::Heading(2, "Vue d'ensemble")
        );
        assert_eq!(classify("#hashtag"), Block::Text("#hashtag"));
        assert_eq!(classify("- Aucune"), Block::Bullet(0, "Aucune"));
        assert_eq!(classify("    * sous-point"), Block::Bullet(2, "sous-point"));
        assert_eq!(classify("12. Douze"), Block::Numbered(0, "12", "Douze"));
        assert_eq!(classify("> cité"), Block::Quote("cité"));
        assert_eq!(classify("- [ ] à faire"), Block::Task(0, false, "à faire"));
        assert_eq!(classify("\t- [x] fait"), Block::Task(1, true, "fait"));
        assert_eq!(classify("- [lien](x)"), Block::Bullet(0, "[lien](x)"));
        assert_eq!(classify("---"), Block::Rule);
        assert_eq!(classify("   "), Block::Blank);
        assert_eq!(classify("2026 était"), Block::Text("2026 était"));
    }

    #[test]
    fn inline_styles() {
        let bold = Style {
            bold: true,
            ..Style::default()
        };
        let italic = Style {
            italic: true,
            ..Style::default()
        };
        let code = Style {
            code: true,
            ..Style::default()
        };
        assert_eq!(
            inline("a **b** *c* `d`"),
            vec![
                ("a ".into(), Style::default()),
                ("b".into(), bold),
                (" ".into(), Style::default()),
                ("c".into(), italic),
                (" ".into(), Style::default()),
                ("d".into(), code),
            ]
        );
    }

    fn text_of(s: &str) -> String {
        inline(s).into_iter().map(|(p, _)| p).collect()
    }

    #[test]
    fn spans_cover_the_whole_text() {
        for text in [
            "a **b *c* d** `e*f` ~~g~~ [h](https://i.fr) \\*j\\* é 📌 **k",
            "",
            "***x***",
            "*\"Une phrase citée\"*",
        ] {
            let joined: String = spans(text).iter().map(|s| &text[s.range.clone()]).collect();
            assert_eq!(joined, text);
        }
    }

    #[test]
    fn links_struck_text_and_escapes() {
        assert_eq!(
            text_of("voir [le site](https://x.fr) ~~non~~"),
            "voir le site non"
        );
        assert_eq!(text_of(r"2 \* 3 [seul] (rien)"), "2 * 3 [seul] (rien)");
        assert!(inline("~~non~~")[0].1.strike);
    }

    #[test]
    fn ai_oddities_become_plain_characters() {
        assert_eq!(text_of("un<br>deux &amp; trois"), "un\ndeux & trois");
        assert_eq!(text_of(r"A $\rightarrow$ B et \(x^2\)"), "A → B et x²");
        assert_eq!(
            text_of("entre 5$ et 10$ environ"),
            "entre 5$ et 10$ environ"
        );
    }

    #[test]
    fn tables_and_code_are_grouped() {
        let text = "Avant\n| **A** | B |\n|---|:-:|\n| 1 | a \\| b |\n\n```rust\nlet x;\n```\nfin";
        assert_eq!(
            elements(text),
            vec![
                Element::Line(Block::Text("Avant")),
                Element::Table {
                    header: true,
                    rows: vec![vec!["**A**", "B"], vec!["1", "a \\| b"]],
                },
                Element::Line(Block::Blank),
                Element::Code(vec!["let x;"]),
                Element::Line(Block::Text("fin")),
            ]
        );
    }

    #[test]
    fn a_markdown_fence_around_the_text_is_ignored() {
        assert_eq!(
            elements("````markdown\n# Titre\n```\ncode\n```\n````"),
            vec![
                Element::Line(Block::Heading(1, "Titre")),
                Element::Code(vec!["code"]),
            ]
        );
    }

    #[test]
    fn table_columns_fit() {
        assert_eq!(column_widths(&[50.0, 50.0], 200.0), vec![100.0, 100.0]);
        let w = column_widths(&[50.0, 600.0, 300.0], 450.0);
        assert!((w.iter().sum::<f32>() - 450.0).abs() < 0.1);
        assert_eq!(w[0], 50.0);
        assert!(w[1] > w[2]);
    }

    #[test]
    fn stray_markers_stay_as_text() {
        assert_eq!(
            inline("2 * 3 = 6 et snake_case_name"),
            vec![("2 * 3 = 6 et snake_case_name".into(), Style::default())]
        );
        assert_eq!(
            inline("**pas fermé"),
            vec![("**pas fermé".into(), Style::default())]
        );
    }
}
