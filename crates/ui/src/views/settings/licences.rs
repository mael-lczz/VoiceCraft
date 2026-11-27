//! Third-party notices: the workspace file `THIRD_PARTY_NOTICES.md` shown as plain text.

use egui::{RichText, ScrollArea, Ui};

use crate::theme::{self, Tokens, size, space};

/// The notices file, embedded at build time.
const NOTICES: &str = include_str!("../../../../../THIRD_PARTY_NOTICES.md");

/// One displayed line of the notices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeLine {
    Heading(u8, String),
    /// A table row, cells joined with " · "; `header` for the first row of a table.
    Row {
        text: String,
        header: bool,
    },
    Text(String),
    Blank,
}

pub fn embedded() -> Vec<NoticeLine> {
    parse(NOTICES)
}

/// Simple Markdown: headings, tables as rows, paragraphs.
pub fn parse(markdown: &str) -> Vec<NoticeLine> {
    let mut out: Vec<NoticeLine> = Vec::new();
    let mut in_table = false;
    for raw in markdown.lines() {
        let line = raw.trim();
        if line.starts_with('|') {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let separator = cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
            if separator {
                continue;
            }
            out.push(NoticeLine::Row {
                text: cells.join(" · "),
                header: !in_table,
            });
            in_table = true;
            continue;
        }
        in_table = false;
        if line.is_empty() {
            if !matches!(out.last(), Some(NoticeLine::Blank) | None) {
                out.push(NoticeLine::Blank);
            }
        } else if let Some(text) = line.strip_prefix('#') {
            let level = 1 + text.chars().take_while(|c| *c == '#').count();
            let text = text.trim_start_matches('#').trim();
            out.push(NoticeLine::Heading(
                u8::try_from(level).unwrap_or(6),
                text.to_owned(),
            ));
        } else {
            out.push(NoticeLine::Text(line.to_owned()));
        }
    }
    out
}

pub fn show_lines(ui: &mut Ui, t: &Tokens, lines: &[NoticeLine]) {
    ScrollArea::vertical()
        .id_salt("licences-scroll")
        .max_height(320.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for line in lines {
                match line {
                    NoticeLine::Heading(level, text) => {
                        let size = if *level <= 1 {
                            size::HEADING
                        } else {
                            size::BODY
                        };
                        ui.add_space(space::XS);
                        ui.label(
                            RichText::new(text)
                                .size(size)
                                .family(theme::semibold())
                                .color(t.text),
                        );
                    }
                    NoticeLine::Row { text, header } => {
                        let rich = RichText::new(text).color(t.text);
                        let rich = if *header {
                            rich.family(theme::semibold())
                        } else {
                            rich
                        };
                        ui.label(rich);
                    }
                    NoticeLine::Text(text) => {
                        ui.label(RichText::new(text).color(t.text));
                    }
                    NoticeLine::Blank => {
                        ui.add_space(space::XS);
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_tables_and_text() {
        let md = "# Title\n\nSome text.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n\n## Next\n";
        assert_eq!(
            parse(md),
            vec![
                NoticeLine::Heading(1, "Title".to_owned()),
                NoticeLine::Blank,
                NoticeLine::Text("Some text.".to_owned()),
                NoticeLine::Blank,
                NoticeLine::Row {
                    text: "A · B".to_owned(),
                    header: true
                },
                NoticeLine::Row {
                    text: "1 · 2".to_owned(),
                    header: false
                },
                NoticeLine::Blank,
                NoticeLine::Heading(2, "Next".to_owned()),
            ]
        );
    }

    #[test]
    fn embedded_file_parses() {
        let lines = embedded();
        assert!(matches!(lines.first(), Some(NoticeLine::Heading(1, _))));
        assert!(lines.iter().any(|l| matches!(l, NoticeLine::Row { .. })));
    }
}
