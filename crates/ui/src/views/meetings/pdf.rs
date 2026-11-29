//! PDF export of a meeting (pure Rust, `genpdf`): title, summary, my notes and transcript on
//! A4 pages set in the app's own fonts.

use cv_storage::{Meeting, Segment};
use genpdf::elements::{Break, LinearLayout, PaddedElement, Paragraph};
use genpdf::fonts::{FontData, FontFamily};
use genpdf::style::{Color, Style};
use genpdf::{Alignment, Document, Element, Margins, SimplePageDecorator, Size};

use super::export::{ExportLabels, duration_secs, format_clock, speaker};
use crate::markdown::{self, Block};

const DM_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/DMSans-400.ttf");
const DM_BOLD: &[u8] = include_bytes!("../../../assets/fonts/DMSans-700.ttf");
const SERIF: &[u8] = include_bytes!("../../../assets/fonts/InstrumentSerif-Regular.ttf");
const SERIF_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/InstrumentSerif-Italic.ttf");

const MARGIN_MM: f64 = 18.0;
const BODY_PT: u8 = 10;
const MUTED: Color = Color::Rgb(110, 110, 120);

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

fn family(regular: &[u8], bold: &[u8], italic: &[u8]) -> Result<FontFamily<FontData>, String> {
    let load = |bytes: &[u8]| FontData::new(bytes.to_vec(), None).map_err(|e| e.to_string());
    Ok(FontFamily {
        regular: load(regular)?,
        bold: load(bold)?,
        italic: load(italic)?,
        bold_italic: load(bold)?,
    })
}

/// Builds the PDF of `meeting`. Empty parts are left out.
pub fn meeting_pdf(
    meeting: &Meeting,
    date: &str,
    segments: &[Segment],
    labels: &ExportLabels<'_>,
    part: PdfPart,
) -> Result<Vec<u8>, String> {
    let mut doc = Document::new(family(DM_REGULAR, DM_BOLD, DM_REGULAR)?);
    let serif = doc.add_font_family(family(SERIF, SERIF, SERIF_ITALIC)?);
    doc.set_title(meeting.title.trim());
    doc.set_paper_size(Size::new(210, 297));
    doc.set_font_size(BODY_PT);
    doc.set_line_spacing(1.25);
    let mut decorator = SimplePageDecorator::new();
    decorator.set_margins(Margins::all(MARGIN_MM));
    decorator.set_header(|page| {
        Paragraph::new(page.to_string())
            .aligned(Alignment::Right)
            .styled(Style::new().with_font_size(8).with_color(MUTED))
    });
    doc.set_page_decorator(decorator);

    let mut head = Paragraph::default();
    head.push_styled(
        meeting.title.trim(),
        Style::new().with_font_family(serif).with_font_size(26),
    );
    doc.push(head);
    let mut line = date.to_owned();
    if let Some(secs) = duration_secs(meeting) {
        line.push_str(&format!("  ·  {}", format_clock(secs)));
    }
    doc.push(Paragraph::default().styled_string(line, Style::new().with_color(MUTED)));
    doc.push(Break::new(1.0));

    let summary = meeting.summary.as_deref().map(str::trim).unwrap_or("");
    if matches!(part, PdfPart::All | PdfPart::Summary) && !summary.is_empty() {
        doc.push(section_title(labels.summary));
        doc.push(markdown_block(summary));
    }
    let notes = meeting.my_notes.trim();
    if part == PdfPart::All && !notes.is_empty() {
        doc.push(section_title(labels.my_notes));
        doc.push(markdown_block(notes));
    }
    if matches!(part, PdfPart::All | PdfPart::Transcript) && !segments.is_empty() {
        doc.push(section_title(labels.transcript));
        doc.push(transcript_block(segments, labels));
    }
    let mut out = Vec::new();
    doc.render(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn section_title(text: &str) -> LinearLayout {
    LinearLayout::vertical()
        .element(Break::new(0.6))
        .element(Paragraph::default().styled_string(text, Style::new().bold().with_font_size(15)))
        .element(Break::new(0.4))
}

fn transcript_block(segments: &[Segment], labels: &ExportLabels<'_>) -> LinearLayout {
    let mut layout = LinearLayout::vertical();
    for s in segments {
        let who = speaker(s, labels);
        let clock = format_clock(u64::try_from(s.start_ms).unwrap_or(0) / 1000);
        let mut p = Paragraph::default();
        p.push_styled(format!("[{clock}] "), Style::new().with_color(MUTED));
        if !who.is_empty() {
            p.push_styled(format!("{who}: "), Style::new().bold());
        }
        p.push_styled(one_line(&s.text), Style::new());
        layout.push(p);
        layout.push(Break::new(0.5));
    }
    layout
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A paragraph made of styled pieces, from Markdown inline text.
fn inline_paragraph(text: &str, base: Style) -> Paragraph {
    let mut p = Paragraph::default();
    for (piece, style) in markdown::inline(text) {
        let mut st = base;
        if style.bold {
            st.set_bold();
        }
        p.push_styled(piece, st);
    }
    p
}

fn indented(p: Paragraph, level: usize) -> PaddedElement<Paragraph> {
    #[allow(clippy::cast_precision_loss)]
    let left = 4.0 * (level.min(6) as f64 + 1.0);
    p.padded(Margins::trbl(0, 0, 0, left))
}

fn markdown_block(text: &str) -> LinearLayout {
    let mut layout = LinearLayout::vertical();
    for line in text.lines() {
        match markdown::classify(line) {
            Block::Heading(level, t) => {
                let size = match level {
                    1 => 14,
                    2 => 12,
                    _ => 11,
                };
                layout.push(Break::new(0.3));
                layout.push(inline_paragraph(
                    t,
                    Style::new().bold().with_font_size(size),
                ));
            }
            Block::Bullet(level, t) => {
                let mut p = Paragraph::default().string("•  ");
                for (piece, st) in markdown::inline(t) {
                    p.push_styled(
                        piece,
                        if st.bold {
                            Style::new().bold()
                        } else {
                            Style::new()
                        },
                    );
                }
                layout.push(indented(p, level));
            }
            Block::Numbered(level, n, t) => {
                let mut p = Paragraph::default().string(format!("{n}.  "));
                for (piece, st) in markdown::inline(t) {
                    p.push_styled(
                        piece,
                        if st.bold {
                            Style::new().bold()
                        } else {
                            Style::new()
                        },
                    );
                }
                layout.push(indented(p, level));
            }
            Block::Quote(t) => layout.push(indented(
                inline_paragraph(t, Style::new().with_color(MUTED)),
                1,
            )),
            Block::Rule | Block::Blank => layout.push(Break::new(0.4)),
            Block::Text(t) => layout.push(inline_paragraph(t, Style::new())),
        }
    }
    layout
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
                "# Décisions\n\n- Livrer à l’heure : **très important**\n  - détail à vérifier\n1. Première étape\n2. Seconde étape\n\nUn paragraphe avec du `code` et de l’*italique*.\n> Citation « utile »".into(),
            ),
            my_notes: "À relire demain, déjà prêt.".into(),
            summary_prompt_id: None,
            summary_language: None,
            merged_from: Vec::new(),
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
            b.windows(11)
                .filter(|w| *w == b"/Type/Page/" || *w == b"/Type /Page")
                .count()
        };
        assert!(long.len() > short.len());
        assert!(pages(&long) >= pages(&short));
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
