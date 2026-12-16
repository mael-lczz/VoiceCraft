//! PDF export of a meeting (written by macOS's text engine): title, summary, my notes and
//! transcript on A4 pages set in the app's own fonts; emojis and every script print.

use cv_platform_macos::pdf::{self, BLACK, Face, FontFiles, GREY, Item, Run};
use cv_storage::{Meeting, Segment};

use super::export::{ExportLabels, duration_secs, format_clock, speaker};
use crate::markdown::{self, Block, Element};

const DM_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/DMSans-400.ttf");
const DM_BOLD: &[u8] = include_bytes!("../../../assets/fonts/DMSans-700.ttf");
const SERIF: &[u8] = include_bytes!("../../../assets/fonts/InstrumentSerif-Regular.ttf");

const BODY_PT: f64 = 10.0;
/// Left shift of each list level.
const INDENT: f64 = 16.0;

/// Which part of the meeting goes into the PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfPart {
    All,
    Summary,
    Transcript,
}

/// Like `export::file_name` but with a `.pdf` extension.
pub fn file_name_ext(title: &str, suffix: &str) -> String {
    let name = super::export::file_name(title, suffix);
    match name.strip_suffix(".md") {
        Some(base) => format!("{base}.pdf"),
        None => name,
    }
}

fn run(text: impl Into<String>, face: Face, size: f64, grey: f64) -> Run {
    Run {
        text: text.into(),
        face,
        size,
        grey,
        strike: false,
    }
}

fn paragraph(runs: Vec<Run>) -> Item {
    Item::Paragraph {
        runs,
        indent: 0.0,
        marker: None,
        bar: false,
    }
}

/// Builds the PDF of `meeting`. Empty parts are left out.
pub fn meeting_pdf(
    meeting: &Meeting,
    date: &str,
    segments: &[Segment],
    labels: &ExportLabels<'_>,
    part: PdfPart,
) -> Result<Vec<u8>, String> {
    let title = meeting.title.trim();
    let mut items = vec![paragraph(vec![run(title, Face::Serif, 26.0, BLACK)])];
    let mut line = date.to_owned();
    if let Some(secs) = duration_secs(meeting) {
        line.push_str(&format!("  ·  {}", format_clock(secs)));
    }
    items.push(paragraph(vec![run(line, Face::Regular, BODY_PT, GREY)]));
    items.push(Item::Space(12.0));

    let summary = meeting.summary.as_deref().map(str::trim).unwrap_or("");
    if matches!(part, PdfPart::All | PdfPart::Summary) && !summary.is_empty() {
        section_title(&mut items, labels.summary);
        markdown_items(&mut items, summary);
    }
    let notes = meeting.my_notes.trim();
    if part == PdfPart::All && !notes.is_empty() {
        section_title(&mut items, labels.my_notes);
        markdown_items(&mut items, notes);
    }
    if matches!(part, PdfPart::All | PdfPart::Transcript) && !segments.is_empty() {
        section_title(&mut items, labels.transcript);
        transcript_items(&mut items, segments, labels);
    }
    let fonts = FontFiles {
        regular: DM_REGULAR,
        bold: DM_BOLD,
        serif: SERIF,
    };
    pdf::render(title, &fonts, &items).ok_or_else(|| "the PDF could not be written".to_owned())
}

fn section_title(items: &mut Vec<Item>, text: &str) {
    items.push(Item::Space(8.0));
    items.push(paragraph(vec![run(text, Face::Bold, 15.0, BLACK)]));
    items.push(Item::Space(5.0));
}

fn transcript_items(items: &mut Vec<Item>, segments: &[Segment], labels: &ExportLabels<'_>) {
    for s in segments {
        let who = speaker(s, labels);
        let clock = format_clock(u64::try_from(s.start_ms).unwrap_or(0) / 1000);
        let mut runs = vec![run(format!("[{clock}] "), Face::Regular, BODY_PT, GREY)];
        if !who.is_empty() {
            runs.push(run(format!("{who}: "), Face::Bold, BODY_PT, BLACK));
        }
        runs.push(run(one_line(&s.text), Face::Regular, BODY_PT, BLACK));
        items.push(paragraph(runs));
        items.push(Item::Space(5.0));
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Styled pieces of Markdown inline text.
fn inline_runs(text: &str, size: f64, grey: f64, bold: bool) -> Vec<Run> {
    markdown::inline(text)
        .into_iter()
        .map(|(piece, style)| Run {
            text: piece,
            face: if style.code {
                Face::Mono
            } else if bold || style.bold {
                Face::Bold
            } else if style.italic {
                Face::Italic
            } else {
                Face::Regular
            },
            size: if style.code { size - 1.0 } else { size },
            grey,
            strike: style.strike,
        })
        .collect()
}

fn list_item(level: usize, marker: &str, text: &str) -> Item {
    #[allow(clippy::cast_precision_loss)]
    let indent = INDENT * (level.min(6) as f64 + 1.0) + 2.0;
    Item::Paragraph {
        runs: inline_runs(text, BODY_PT, BLACK, false),
        indent,
        marker: Some(run(marker, Face::Regular, BODY_PT, GREY)),
        bar: false,
    }
}

fn markdown_items(items: &mut Vec<Item>, text: &str) {
    for element in markdown::elements(text) {
        let block = match element {
            Element::Line(block) => block,
            Element::Code(lines) => {
                for line in lines {
                    let text = if line.is_empty() { " " } else { line };
                    items.push(paragraph(vec![run(text, Face::Mono, BODY_PT - 1.0, BLACK)]));
                }
                items.push(Item::Space(5.0));
                continue;
            }
            Element::Table { header, rows } => {
                items.push(Item::Space(4.0));
                items.push(Item::Table {
                    header,
                    rows: rows
                        .iter()
                        .enumerate()
                        .map(|(r, row)| {
                            let bold = header && r == 0;
                            row.iter()
                                .map(|c| inline_runs(c, BODY_PT - 1.0, BLACK, bold))
                                .collect()
                        })
                        .collect(),
                });
                items.push(Item::Space(4.0));
                continue;
            }
        };
        match block {
            Block::Heading(level, t) => {
                let size = match level {
                    1 => 15.0,
                    2 => 12.5,
                    _ => 11.0,
                };
                items.push(Item::Space(5.0));
                items.push(paragraph(inline_runs(t, size, BLACK, true)));
                items.push(Item::Space(2.0));
            }
            Block::Bullet(level, t) => {
                items.push(list_item(level, if level == 0 { "•" } else { "◦" }, t));
            }
            Block::Numbered(level, n, t) => items.push(list_item(level, &format!("{n}."), t)),
            Block::Task(level, done, t) => {
                items.push(list_item(level, if done { "☑" } else { "☐" }, t));
            }
            Block::Quote(t) => items.push(Item::Paragraph {
                runs: inline_runs(t, BODY_PT, GREY, false),
                indent: INDENT,
                marker: None,
                bar: true,
            }),
            Block::Rule => items.push(Item::Rule),
            Block::Blank => items.push(Item::Space(5.0)),
            Block::Text(t) => items.push(paragraph(inline_runs(t, BODY_PT, BLACK, false))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::{MeetingId, SegmentId};
    use cv_storage::{MeetingStatus, SegmentSource};

    const LABELS: ExportLabels<'static> = ExportLabels {
        summary: "Résumé",
        my_notes: "Mes notes",
        transcript: "Transcription",
        me: "Moi",
        them: "Eux",
        file: "Enregistrement",
        speakers: &[],
    };

    fn meeting() -> Meeting {
        Meeting {
            id: MeetingId(1),
            title: "Réunion d’équipe « été »".into(),
            started_at_ms: 1_000,
            ended_at_ms: Some(3_700_000),
            status: MeetingStatus::Done,
            summary: Some(
                "# Décisions\n\n- Livrer à l’heure : **très important**\n  - détail à vérifier\n1. Première étape\n2. Seconde étape\n\nUn paragraphe avec du `code`, de l’*italique* et du ~~barré~~ → 📌 ≥ 漢.\n> Citation « utile »\n\n## 🎬 **Formats**\n| **Critère** | Spot | Reel |\n|---|---|---|\n| **Ratio** | 16:9 ✅ | 9:16, vertical, pensé pour le téléphone et les réseaux sociaux |\n\n---\n- [x] fait\n- [ ] à faire".into(),
            ),
            my_notes: "À relire demain, déjà prêt.".into(),
            summary_prompt_id: None,
            summary_language: None,
            merged_from: Vec::new(),
            folder: None,
            summary_error: None,
        }
    }

    fn segments(n: i64) -> Vec<Segment> {
        (0..n)
            .map(|i| Segment {
                id: SegmentId(i),
                meeting_id: MeetingId(1),
                source: if i % 2 == 0 {
                    SegmentSource::Me
                } else {
                    SegmentSource::Them
                },
                start_ms: i * 5_000,
                end_ms: i * 5_000 + 4_000,
                text: "Voilà ce que nous avons décidé à propos de l’été : « rien ne change », \
                       sauf les échéances qui évolueront très probablement à la fin du mois."
                    .into(),
                speaker: None,
            })
            .collect()
    }

    #[test]
    fn every_part_gives_a_pdf() {
        for part in [PdfPart::All, PdfPart::Summary, PdfPart::Transcript] {
            let bytes = meeting_pdf(
                &meeting(),
                "28/11/2026 à 19:04",
                &segments(200),
                &LABELS,
                part,
            )
            .expect("pdf");
            assert!(bytes.starts_with(b"%PDF"), "{part:?}");
        }
    }

    #[test]
    fn empty_meeting_still_renders() {
        let m = Meeting {
            summary: None,
            my_notes: String::new(),
            ..meeting()
        };
        let bytes = meeting_pdf(&m, "d", &[], &LABELS, PdfPart::All).expect("pdf");
        assert!(bytes.starts_with(b"%PDF"));
    }

    #[test]
    fn long_transcript_takes_several_pages() {
        let short =
            meeting_pdf(&meeting(), "d", &segments(2), &LABELS, PdfPart::Transcript).expect("pdf");
        let long = meeting_pdf(
            &meeting(),
            "d",
            &segments(300),
            &LABELS,
            PdfPart::Transcript,
        )
        .expect("pdf");
        let pages = |b: &[u8]| {
            b.windows(12)
                .filter(|w| *w == b"/Type /Page " || *w == b"/Type /Page\n")
                .count()
        };
        assert!(long.len() > short.len());
        assert_eq!(pages(&short), 1);
        assert!(pages(&long) > 5);
    }

    #[test]
    fn sample_pdf_written() {
        // Writes a sample PDF for a visual check when VOICECRAFT_SAMPLE_PDF_DIR is set.
        let Ok(dir) = std::env::var("VOICECRAFT_SAMPLE_PDF_DIR") else {
            return;
        };
        if std::path::Path::new(&dir).is_dir() {
            let bytes = meeting_pdf(
                &meeting(),
                "28/11/2026 à 19:04",
                &segments(120),
                &LABELS,
                PdfPart::All,
            )
            .expect("pdf");
            std::fs::write(format!("{dir}/sample-meeting.pdf"), bytes).expect("write");
        }
    }

    #[test]
    fn pdf_file_names() {
        assert_eq!(file_name_ext("a/b", "Résumé"), "a-b - Résumé.pdf");
    }
}
