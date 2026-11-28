//! A small Markdown renderer for AI answers and summaries: headings, bullet and numbered lists
//! (nested by indentation), quotes, rules, and inline **bold**, *italic* and `code`. Anything
//! else is shown as plain text, so nothing is ever lost.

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
    Quote(&'a str),
    Rule,
    Blank,
    Text(&'a str),
}

/// Classifies one line.
pub fn classify(line: &str) -> Block<'_> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    let level = indent / 2;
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
            return Block::Bullet(level, rest.trim_start());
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

/// Inline style of a piece of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

/// Splits inline text into styled pieces (`**bold**`, `__bold__`, `*italic*`, `_italic_`,
/// `` `code` ``). Unclosed markers are kept as text.
pub fn inline(text: &str) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut style = Style::default();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    let closes = |from: usize, marker: &[char]| -> bool {
        let n = marker.len();
        (from..chars.len().saturating_sub(n - 1)).any(|j| chars[j..j + n] == *marker)
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let flush = |out: &mut Vec<(String, Style)>, current: &mut String, style: Style| {
            if !current.is_empty() {
                out.push((std::mem::take(current), style));
            }
        };
        if c == '`' && (style.code || closes(i + 1, &['`'])) {
            flush(&mut out, &mut current, style);
            style.code = !style.code;
            i += 1;
            continue;
        }
        if !style.code && (c == '*' || c == '_') {
            let double = chars.get(i + 1) == Some(&c);
            // `_` inside a word (snake_case) is not a marker.
            let in_word = c == '_'
                && i > 0
                && chars[i - 1].is_alphanumeric()
                && chars
                    .get(i + if double { 2 } else { 1 })
                    .is_some_and(|n| n.is_alphanumeric());
            if !in_word {
                if double && (style.bold || closes(i + 2, &[c, c])) {
                    flush(&mut out, &mut current, style);
                    style.bold = !style.bold;
                    i += 2;
                    continue;
                }
                let next_is_space = chars.get(i + 1).is_none_or(|n| n.is_whitespace());
                if !double && (style.italic || (!next_is_space && closes(i + 1, &[c]))) {
                    flush(&mut out, &mut current, style);
                    style.italic = !style.italic;
                    i += 1;
                    continue;
                }
            }
        }
        current.push(c);
        i += 1;
    }
    if !current.is_empty() {
        out.push((current, style));
    }
    out
}

fn inline_job(t: &Tokens, text: &str, font_size: f32, base: FontFamily, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (piece, style) in inline(text) {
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
        job.append(
            &piece,
            0.0,
            TextFormat {
                font_id: FontId::new(size, family),
                color: t.ink,
                italics: style.italic,
                background: if style.code {
                    t.surface_alt
                } else {
                    egui::Color32::TRANSPARENT
                },
                ..Default::default()
            },
        );
    }
    job.wrap.max_width = wrap;
    job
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
    for line in text.lines() {
        let block = classify(line);
        let width = ui.available_width();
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
                ui.add(wrapped(inline_job(t, title, font_size, family, width)));
            }
            Block::Bullet(level, item) | Block::Numbered(level, _, item) => {
                let marker = match block {
                    Block::Numbered(_, n, _) => format!("{n}."),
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
