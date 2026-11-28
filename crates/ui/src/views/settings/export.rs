//! Export of the dictation history as JSON or Markdown (pure functions, no I/O).

use chrono::{DateTime, Local, TimeZone};
use cv_storage::HistoryEntry;

use crate::format::format_ms;

/// Texts of the Markdown export.
pub struct MarkdownLabels<'a> {
    /// Document title (first level heading).
    pub title: &'a str,
    /// strftime pattern of the entry headings.
    pub date_pattern: &'a str,
}

/// Escapes a string as a JSON string literal (with quotes).
fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_opt(s: Option<&str>) -> String {
    s.map_or_else(|| "null".to_owned(), json_string)
}

fn rfc3339<Tz: TimeZone>(ms: i64, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    DateTime::from_timestamp_millis(ms)
        .map(|utc| utc.with_timezone(tz).to_rfc3339())
        .unwrap_or_default()
}

/// The history as a JSON document, in the order given.
pub fn history_json<Tz: TimeZone>(entries: &[HistoryEntry], now_ms: i64, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let items: Vec<String> = entries
        .iter()
        .map(|e| {
            format!(
                "    {{\"date\":{},\"text\":{},\"raw_text\":{},\"language\":{},\"duration_ms\":{},\"app\":{},\"pasted\":{}}}",
                json_string(&rfc3339(e.created_at_ms, tz)),
                json_string(&e.text),
                json_string(&e.raw_text),
                json_opt(e.language.as_deref()),
                e.duration_ms,
                json_opt(e.target_app.as_deref()),
                e.pasted
            )
        })
        .collect();
    let entries_json = if items.is_empty() {
        "[]".to_owned()
    } else {
        format!("[\n{}\n  ]", items.join(",\n"))
    };
    format!(
        "{{\n  \"app\":\"VoiceCraft\",\n  \"exported_at\":{},\n  \"entries\":{}\n}}\n",
        json_string(&rfc3339(now_ms, tz)),
        entries_json
    )
}

/// JSON export in the local time zone.
pub fn history_json_local(entries: &[HistoryEntry], now_ms: i64) -> String {
    history_json(entries, now_ms, &Local)
}

/// The history as Markdown: a heading with the date, then the text, per entry.
pub fn history_markdown<Tz: TimeZone>(
    entries: &[HistoryEntry],
    labels: &MarkdownLabels<'_>,
    tz: &Tz,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let mut out = format!("# {}\n", labels.title);
    for e in entries {
        out.push_str("\n## ");
        out.push_str(&format_ms(e.created_at_ms, tz, labels.date_pattern));
        out.push_str("\n\n");
        out.push_str(e.text.trim());
        out.push('\n');
    }
    out
}

/// Markdown export in the local time zone.
pub fn history_markdown_local(entries: &[HistoryEntry], labels: &MarkdownLabels<'_>) -> String {
    history_markdown(entries, labels, &Local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use cv_domain::HistoryId;

    fn entry(ms: i64, text: &str) -> HistoryEntry {
        HistoryEntry {
            id: HistoryId(1),
            created_at_ms: ms,
            text: text.to_owned(),
            raw_text: "raw".to_owned(),
            engine: "parakeet".to_owned(),
            language: Some("fr".to_owned()),
            duration_ms: 1500,
            target_app: None,
            pasted: true,
            audio_path: None,
        }
    }

    #[test]
    fn json_escapes_special_characters() {
        assert_eq!(
            json_string("a\"b\\c\nd\te\u{1}é"),
            "\"a\\\"b\\\\c\\nd\\te\\u0001é\""
        );
    }

    #[test]
    fn json_has_the_documented_shape() {
        let json = history_json(&[entry(0, "Salut \"toi\"")], 0, &Utc);
        assert!(json.contains("\"app\":\"VoiceCraft\""));
        assert!(json.contains("\"exported_at\":\"1970-01-01T00:00:00+00:00\""));
        assert!(json.contains("\"text\":\"Salut \\\"toi\\\"\""));
        assert!(json.contains("\"language\":\"fr\""));
        assert!(json.contains("\"duration_ms\":1500"));
        assert!(json.contains("\"app\":null"));
        assert!(json.contains("\"pasted\":true"));
    }

    #[test]
    fn json_of_nothing_has_an_empty_list() {
        assert!(history_json(&[], 0, &Utc).contains("\"entries\":[]"));
    }

    #[test]
    fn markdown_has_one_heading_per_entry() {
        let labels = MarkdownLabels {
            title: "History",
            date_pattern: "%Y-%m-%d %H:%M",
        };
        let md = history_markdown(&[entry(0, " one "), entry(60_000, "two")], &labels, &Utc);
        assert_eq!(
            md,
            "# History\n\n## 1970-01-01 00:00\n\none\n\n## 1970-01-01 00:01\n\ntwo\n"
        );
    }
}
