//! How the notes editor shows Markdown while it is typed: titles, bullets, check boxes,
//! separators and inline styles. Punctuation such as `**` only shows on the line being edited.
//! The displayed text has exactly as many characters as the notes, so the text cursor stays
//! right (a `-` may be shown as `•`, a `**` as nothing, but never removed).

use std::ops::Range;
use std::sync::Arc;

use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Galley, Pos2, Rect, Stroke, Ui, pos2};

use super::edit::{self, Marker};
use crate::markdown;
use crate::theme::{self, Tokens, size};

/// Size of the characters that must not show (zero is not allowed).
const HIDDEN_SIZE: f32 = 0.2;
/// Extra width of each space of indentation.
const INDENT_SPACING: f32 = 6.0;

fn base(color: Color32) -> TextFormat {
    TextFormat::simple(FontId::new(size::BODY, FontFamily::Proportional), color)
}

fn hidden() -> TextFormat {
    TextFormat::simple(
        FontId::new(HIDDEN_SIZE, FontFamily::Proportional),
        Color32::TRANSPARENT,
    )
}

/// A line of the notes, as the display sees it.
struct Line<'a> {
    text: &'a str,
    range: Range<usize>,
    /// Inside a code block (its fences included).
    code: bool,
}

fn lines(text: &str) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let (mut start, mut code) = (0, false);
    for line in text.split('\n') {
        let fence = line.trim_start().starts_with("```");
        out.push(Line {
            text: line,
            range: start..start + line.len(),
            code: code || fence,
        });
        code ^= fence;
        start += line.len() + 1;
    }
    out
}

/// Whether the cursor or the selection touches a line.
fn is_active(line: &Line<'_>, active: Option<&Range<usize>>) -> bool {
    active.is_some_and(|a| a.start <= line.range.end && a.end >= line.range.start)
}

/// The notes laid out with their styles.
pub fn job(text: &str, active: Option<&Range<usize>>, t: &Tokens) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (index, line) in lines(text).iter().enumerate() {
        if index > 0 {
            job.append("\n", 0.0, base(t.ink));
        }
        line_job(&mut job, line, is_active(line, active), t);
    }
    job
}

fn line_job(job: &mut LayoutJob, line: &Line<'_>, active: bool, t: &Tokens) {
    let text = line.text;
    if line.code {
        let format = TextFormat {
            background: t.surface_alt,
            ..TextFormat::simple(
                FontId::new(size::BODY - 1.5, FontFamily::Monospace),
                if text.trim_start().starts_with("```") {
                    t.muted
                } else {
                    t.ink
                },
            )
        };
        job.append(text, 0.0, format);
        return;
    }
    if edit::is_rule(text) {
        // Painted as a line by `decorate` when it is not being edited.
        let color = if active {
            t.muted
        } else {
            Color32::TRANSPARENT
        };
        job.append(text, 0.0, base(color));
        return;
    }
    let p = edit::prefix(text);
    let (indent, rest) = text.split_at(p.indent);
    let marker = &rest[..p.len - p.indent];
    let content = &text[p.len..];
    if !indent.is_empty() {
        let format = TextFormat {
            extra_letter_spacing: if p.marker.is_list() {
                INDENT_SPACING
            } else {
                0.0
            },
            ..base(t.ink)
        };
        job.append(indent, 0.0, format);
    }
    let mut style = markdown::Style::default();
    let (mut family, mut font_size, mut color) = (FontFamily::Proportional, size::BODY, t.ink);
    let mark = TextFormat {
        font_id: FontId::new(size::BODY, theme::semibold()),
        ..base(t.violet)
    };
    match p.marker {
        Marker::None => {}
        Marker::Bullet(_) => {
            let bullet = if p.indent == 0 { "•" } else { "◦" };
            job.append(bullet, 0.0, mark);
            let space = TextFormat {
                extra_letter_spacing: 4.0,
                ..base(t.ink)
            };
            job.append(" ", 0.0, space);
        }
        Marker::Number(..) => job.append(marker, 0.0, mark),
        Marker::Task(done) => {
            let big = TextFormat::simple(
                FontId::new(size::BODY + 3.0, FontFamily::Proportional),
                t.violet,
            );
            job.append("- ", 0.0, hidden());
            job.append(if done { "☑" } else { "☐" }, 0.0, big);
            job.append(if done { "x]" } else { " ]" }, 0.0, hidden());
            job.append(" ", 0.0, base(t.ink));
            if done {
                style.strike = true;
                color = t.muted;
            }
        }
        Marker::Quote => {
            // The bar is painted by `decorate`.
            job.append(marker, 0.0, base(Color32::TRANSPARENT));
            color = t.muted;
        }
        Marker::Heading(level) => {
            (font_size, family) = match level {
                1 => (size::DISPLAY, theme::serif()),
                2 => (size::TITLE + 2.0, theme::serif()),
                _ => (size::HEADING, theme::semibold()),
            };
            let format = if active {
                TextFormat::simple(FontId::new(font_size, family.clone()), t.muted)
            } else {
                hidden()
            };
            job.append(marker, 0.0, format);
        }
    }
    for span in markdown::spans(content) {
        let piece = &content[span.range];
        if span.marker && !active {
            job.append(piece, 0.0, hidden());
            continue;
        }
        let shown = markdown::Style {
            strike: style.strike || span.style.strike,
            // In a title, bold would only change the typeface.
            bold: span.style.bold && !matches!(p.marker, Marker::Heading(_)),
            ..span.style
        };
        let mut format = markdown::format_of(t, shown, font_size, &family);
        format.color = if span.marker { t.muted } else { color };
        job.append(piece, 0.0, format);
    }
}

/// The editor's text as it was painted.
pub struct Painted<'a> {
    pub galley: &'a Arc<Galley>,
    pub pos: Pos2,
    pub clip: Rect,
    /// Right end of the text area.
    pub right: f32,
}

impl Painted<'_> {
    /// Place of the character before which the cursor would be at `byte`.
    fn cursor_rect(&self, text: &str, byte: usize) -> Rect {
        let index = text.get(..byte).unwrap_or(text).chars().count();
        self.galley
            .pos_from_cursor(CCursor::new(index))
            .translate(self.pos.to_vec2())
    }
}

/// Paints the separators and the bars of quotes over the text.
pub fn decorate(
    ui: &Ui,
    t: &Tokens,
    text: &str,
    active: Option<&Range<usize>>,
    painted: &Painted<'_>,
) {
    let painter = ui.painter().with_clip_rect(painted.clip);
    for line in lines(text).iter().filter(|l| !l.code) {
        if edit::is_rule(line.text) {
            if !is_active(line, active) {
                let at = painted.cursor_rect(text, line.range.start);
                let x = painted.pos.x..=painted.right;
                painter.hline(x, at.center().y, Stroke::new(1.5, t.line));
            }
        } else if edit::prefix(line.text).marker == Marker::Quote {
            let top = painted.cursor_rect(text, line.range.start);
            let bottom = painted.cursor_rect(text, line.range.end);
            let bar = Rect::from_min_max(
                pos2(top.left(), top.top()),
                pos2(top.left() + 3.0, bottom.bottom()),
            );
            painter.rect_filled(bar, 2.0, t.violet);
        }
    }
}

/// The check box under the pointer: an offset in its line.
pub fn task_under(text: &str, painted: &Painted<'_>, pointer: Pos2) -> Option<usize> {
    lines(text).iter().filter(|l| !l.code).find_map(|line| {
        let p = edit::prefix(line.text);
        if !matches!(p.marker, Marker::Task(_)) {
            return None;
        }
        // The box stands for the `[`, two bytes after the dash.
        let at = line.range.start + p.indent + 2;
        let left = painted.cursor_rect(text, at);
        let right = painted.cursor_rect(text, at + 1);
        let hit = Rect::from_min_max(
            pos2(left.left() - 3.0, left.top()),
            pos2(right.left() + 3.0, left.bottom()),
        );
        hit.contains(pointer).then_some(line.range.start)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "# Titre **gras** 📌\n- a *b*\n  - [x] fait ~~c~~\n  - [ ] été\n12. n\n> cite\n---\n```\ncode **x**\n```\nfin `c` [l](u)\n\n";

    #[test]
    fn the_display_has_the_same_characters_as_the_notes() {
        for active in [None, Some(0..0), Some(25..60), Some(0..NOTES.len())] {
            let job = job(NOTES, active.as_ref(), &Tokens::LIGHT);
            assert_eq!(job.text.chars().count(), NOTES.chars().count());
            assert_eq!(job.text.matches('\n').count(), NOTES.matches('\n').count());
        }
    }

    #[test]
    fn markers_are_replaced() {
        let shown = job("- a\n- [x] b\n- [ ] c", None, &Tokens::LIGHT).text;
        assert_eq!(shown, "• a\n- ☑x] b\n- ☐ ] c");
    }

    #[test]
    fn punctuation_only_shows_on_the_edited_line() {
        let visible = |active: Option<Range<usize>>| {
            let job = job("**a**\n**b**", active.as_ref(), &Tokens::LIGHT);
            job.sections
                .iter()
                .filter(|s| s.format.color != Color32::TRANSPARENT)
                .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
                .collect::<String>()
        };
        assert_eq!(visible(None), "a\nb");
        assert_eq!(visible(Some(1..1)), "**a**\nb");
        assert_eq!(visible(Some(7..7)), "a\n**b**");
    }
}
