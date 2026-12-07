//! Text editing of the meeting notes: what Return, Tab, Backspace and the toolbar do to lists,
//! quotes, titles and inline styles. The notes are Markdown text; offsets are bytes.

use std::ops::Range;

/// What a line starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    None,
    Bullet(char),
    Number(u32, char),
    Task(bool),
    Quote,
    Heading(usize),
}

impl Marker {
    pub fn is_list(self) -> bool {
        matches!(self, Self::Bullet(_) | Self::Number(..) | Self::Task(_))
    }

    fn same_kind(self, other: Self) -> bool {
        match (self, other) {
            (Self::Heading(a), Self::Heading(b)) => a == b,
            _ => std::mem::discriminant(&self) == std::mem::discriminant(&other),
        }
    }

    /// The marker as typed, with its space.
    fn text(self) -> String {
        match self {
            Self::None => String::new(),
            Self::Bullet(c) => format!("{c} "),
            Self::Number(n, c) => format!("{n}{c} "),
            Self::Task(done) => format!("- [{}] ", if done { 'x' } else { ' ' }),
            Self::Quote => "> ".to_owned(),
            Self::Heading(n) => format!("{} ", "#".repeat(n)),
        }
    }

    /// The marker of the next line of the same list.
    fn next(self) -> Self {
        match self {
            Self::Number(n, c) => Self::Number(n.saturating_add(1), c),
            Self::Task(_) => Self::Task(false),
            other => other,
        }
    }
}

/// The start of a line: white space, then a marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefix {
    /// Bytes of white space.
    pub indent: usize,
    pub marker: Marker,
    /// Bytes up to the text (white space and marker).
    pub len: usize,
}

/// Reads the start of a line.
pub fn prefix(line: &str) -> Prefix {
    let rest = line.trim_start_matches([' ', '\t']);
    let indent = line.len() - rest.len();
    let found = |marker: Marker, len: usize| Prefix {
        indent,
        marker,
        len: indent + len,
    };
    if let Some(after) = rest.strip_prefix("- [")
        && let Some(done) = after.chars().next()
        && matches!(done, ' ' | 'x' | 'X')
        && after[1..].starts_with("] ")
    {
        return found(Marker::Task(done != ' '), 6);
    }
    let mut chars = rest.chars();
    if let Some(c) = chars.next()
        && matches!(c, '-' | '*' | '+' | '•')
        && chars.next() == Some(' ')
    {
        return found(Marker::Bullet(c), c.len_utf8() + 1);
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=3).contains(&digits)
        && let Some(sep) = rest[digits..].chars().next()
        && matches!(sep, '.' | ')')
        && rest[digits + 1..].starts_with(' ')
        && let Ok(n) = rest[..digits].parse()
    {
        return found(Marker::Number(n, sep), digits + 2);
    }
    if rest.starts_with("> ") {
        return found(Marker::Quote, 2);
    }
    let hashes = rest.bytes().take_while(|b| *b == b'#').count();
    if indent == 0 && (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        return found(Marker::Heading(hashes), hashes + 1);
    }
    found(Marker::None, 0)
}

/// A separator line: `---`, `***` or `___`.
pub fn is_rule(line: &str) -> bool {
    let text = line.trim();
    text.len() >= 3
        && ['-', '*', '_']
            .iter()
            .any(|m| text.chars().all(|c| c == *m))
}

/// A text and the selection in it (equal ends: just a cursor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub text: String,
    pub selection: Range<usize>,
}

/// `at` moved back onto the start of a character (and into the text). An offset can come from
/// an older version of the text, where it fell elsewhere (a letter such as « é » takes two bytes).
pub fn boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// `selection` with both ends on the start of a character.
fn bounded(text: &str, selection: Range<usize>) -> Range<usize> {
    let start = boundary(text, selection.start);
    start..boundary(text, selection.end).max(start)
}

/// Range of the line around `at`, without its line break.
pub fn line_at(text: &str, at: usize) -> Range<usize> {
    let at = boundary(text, at);
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    start..end
}

/// `text` with `range` replaced.
fn replaced(text: &str, range: Range<usize>, with: &str) -> String {
    let mut out = String::with_capacity(text.len() + with.len());
    out.push_str(&text[..range.start]);
    out.push_str(with);
    out.push_str(&text[range.end..]);
    out
}

fn cursor(text: String, at: usize) -> Edited {
    Edited {
        text,
        selection: at..at,
    }
}

/// Return: continues the list or the quote; on an empty item, leaves it (one level at a time).
/// `None`: an ordinary new line.
pub fn enter(text: &str, at: usize) -> Option<Edited> {
    let at = boundary(text, at);
    let range = line_at(text, at);
    let line = &text[range.clone()];
    let p = prefix(line);
    if !(p.marker.is_list() || p.marker == Marker::Quote) || at < range.start + p.len {
        return None;
    }
    if line[p.len..].trim().is_empty() {
        return backspace(text, range.start + p.len);
    }
    let new = format!("\n{}{}", &line[..p.indent], p.marker.next().text());
    // The space before the cut goes with the line break.
    let start = range.start + p.len + line[p.len..at - range.start].trim_end().len();
    let after = at + text[at..range.end].len() - text[at..range.end].trim_start().len();
    let out = replaced(text, start..after, &new);
    Some(renumbered(cursor(out, start + new.len())))
}

/// Backspace right after a marker: one level less, or no marker any more.
pub fn backspace(text: &str, at: usize) -> Option<Edited> {
    let at = boundary(text, at);
    let range = line_at(text, at);
    let line = &text[range.clone()];
    let p = prefix(line);
    if p.marker == Marker::None || at != range.start + p.len {
        return None;
    }
    if p.indent > 0 && p.marker.is_list() {
        return indent(text, at..at, true);
    }
    let out = replaced(text, range.start..range.start + p.len, "");
    Some(renumbered(cursor(out, range.start)))
}

/// Tab (or Shift-Tab with `out`) on list items: one level more (or less). `None` when the
/// selection has no list item.
pub fn indent(text: &str, selection: Range<usize>, out: bool) -> Option<Edited> {
    let selection = bounded(text, selection);
    let lines = lines_of(text, &selection);
    if !lines
        .iter()
        .any(|r| prefix(&text[r.clone()]).marker.is_list())
    {
        return None;
    }
    let mut result = text.to_owned();
    let mut sel = selection;
    for range in lines.into_iter().rev() {
        let line = &text[range.clone()];
        if line.trim().is_empty() {
            continue;
        }
        if out {
            let cut = if line.starts_with('\t') {
                1
            } else {
                line.bytes().take(2).take_while(|b| *b == b' ').count()
            };
            result.replace_range(range.start..range.start + cut, "");
            sel.start = shifted(sel.start, range.start, cut, 0);
            sel.end = shifted(sel.end, range.start, cut, 0);
        } else {
            result.insert_str(range.start, "  ");
            sel.start = shifted(sel.start, range.start, 0, 2);
            sel.end = shifted(sel.end, range.start, 0, 2);
        }
    }
    Some(renumbered(Edited {
        text: result,
        selection: sel,
    }))
}

/// Where an offset goes when `cut` bytes at `at` become `added` bytes.
fn shifted(offset: usize, at: usize, cut: usize, added: usize) -> usize {
    if offset < at {
        offset
    } else if offset < at + cut {
        at + added
    } else {
        offset - cut + added
    }
}

/// Ranges of the lines touched by a selection.
fn lines_of(text: &str, selection: &Range<usize>) -> Vec<Range<usize>> {
    let mut out = vec![line_at(text, selection.start)];
    while let Some(last) = out.last()
        && last.end < selection.end
    {
        out.push(line_at(text, last.end + 1));
    }
    out
}

/// Toolbar: gives the selected lines this marker, or takes it away when they all have it.
pub fn set_marker(text: &str, selection: Range<usize>, marker: Marker) -> Edited {
    let selection = bounded(text, selection);
    let lines = lines_of(text, &selection);
    let several = lines.len() > 1;
    let used = |r: &Range<usize>| !several || !text[r.clone()].trim().is_empty();
    let all_have = lines
        .iter()
        .filter(|r| used(r))
        .all(|r| prefix(&text[r.clone()]).marker.same_kind(marker));
    let mut result = text.to_owned();
    let mut sel = selection;
    let mut count = u32::try_from(lines.iter().filter(|r| used(r)).count()).unwrap_or(0);
    for range in lines.iter().rev().filter(|r| used(r)) {
        let p = prefix(&text[range.clone()]);
        let new = if all_have {
            Marker::None
        } else {
            match marker {
                Marker::Number(_, c) => Marker::Number(count, c),
                other => other,
            }
        };
        count = count.saturating_sub(1);
        // Titles and quotes are not indented.
        let keeps_indent = new.is_list() || (new == Marker::None && p.marker.is_list());
        let from = range.start + if keeps_indent { p.indent } else { 0 };
        let cut = range.start + p.len - from;
        let with = new.text();
        result.replace_range(from..from + cut, &with);
        for end in [&mut sel.start, &mut sel.end] {
            *end = shifted(*end, from, cut, with.len());
        }
    }
    renumbered(Edited {
        text: result,
        selection: sel,
    })
}

/// Toolbar: puts the selection (or the word under the cursor) between `mark`s, or removes them.
pub fn wrap(text: &str, selection: Range<usize>, mark: &str) -> Edited {
    let mut sel = bounded(text, selection);
    if sel.is_empty() {
        let line = line_at(text, sel.start);
        let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '’';
        let before = text[line.start..sel.start]
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(sel.start, |(i, _)| line.start + i);
        let after = text[sel.start..line.end]
            .char_indices()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(sel.start, |(i, c)| sel.start + i + c.len_utf8());
        sel = before..after;
    } else {
        // White space at the ends stays out of the style.
        let inner = &text[sel.clone()];
        let lead = inner.len() - inner.trim_start().len();
        let tail = inner.len() - inner.trim_end().len();
        if lead + tail < inner.len() {
            sel = sel.start + lead..sel.end - tail;
        }
    }
    let n = mark.len();
    let outside = text[..sel.start].ends_with(mark) && text[sel.end..].starts_with(mark);
    // The `*` of a `**` is not an italic mark.
    let single = mark.len() == 1;
    let doubled = single
        && text[..sel.start].ends_with(&mark.repeat(2))
        && !text[..sel.start].ends_with(&mark.repeat(3));
    if outside && !doubled {
        let out = replaced(text, sel.end..sel.end + n, "");
        let out = replaced(&out, sel.start - n..sel.start, "");
        return Edited {
            text: out,
            selection: sel.start - n..sel.end - n,
        };
    }
    let out = replaced(text, sel.end..sel.end, mark);
    let out = replaced(&out, sel.start..sel.start, mark);
    Edited {
        text: out,
        selection: sel.start + n..sel.end + n,
    }
}

/// Toolbar: a separator under the current line, the cursor below it.
pub fn insert_rule(text: &str, at: usize) -> Edited {
    let at = boundary(text, at);
    let range = line_at(text, at);
    let empty = text[range.clone()].trim().is_empty();
    let from = if empty { range.start } else { range.end };
    let mut new = String::new();
    if !empty {
        new.push('\n');
    }
    new.push_str("---\n");
    let rest_has_line = text[range.end..].starts_with('\n');
    let out = replaced(text, from..range.end, &new);
    // An existing next line is used when there is one right after.
    if rest_has_line {
        let out = replaced(&out, from + new.len() - 1..from + new.len(), "");
        return cursor(out, from + new.len());
    }
    cursor(out, from + new.len())
}

/// Checks or unchecks the task whose line contains `at`.
pub fn toggle_task(text: &str, at: usize) -> Option<String> {
    let range = line_at(text, at);
    let p = prefix(&text[range.clone()]);
    let Marker::Task(done) = p.marker else {
        return None;
    };
    let mark = range.start + p.indent + 3;
    Some(replaced(text, mark..mark + 1, if done { " " } else { "x" }))
}

/// After typing: `[] ` and `[ ] ` at the start of a line become a check box.
pub fn typed(text: &str, at: usize) -> Option<Edited> {
    let at = boundary(text, at);
    let range = line_at(text, at);
    let before = &text[range.start..at];
    let bare = before.trim_start_matches([' ', '\t']);
    let indent = before.len() - bare.len();
    let done = match bare {
        "[] " | "[ ] " => false,
        "[x] " => true,
        _ => return None,
    };
    let with = Marker::Task(done).text();
    let from = range.start + indent;
    let out = replaced(text, from..at, &with);
    Some(cursor(out, from + with.len()))
}

/// Numbers the items of each numbered list in order (from the number of its first item).
pub fn renumbered(edited: Edited) -> Edited {
    let mut out = String::with_capacity(edited.text.len());
    let mut sel = edited.selection;
    // (indentation, next number) of the open lists, outermost first.
    let mut open: Vec<(usize, u32)> = Vec::new();
    for (index, line) in edited.text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let p = prefix(line);
        let level = crate::markdown::indent_level(line);
        let blank = line.trim().is_empty();
        if blank || (!p.marker.is_list() && level == 0) {
            open.clear();
        } else {
            open.retain(|(l, _)| *l <= level);
        }
        if let Marker::Number(n, c) = p.marker {
            let number = match open.last_mut() {
                Some((l, next)) if *l == level => {
                    let number = *next;
                    *next = next.saturating_add(1);
                    number
                }
                _ => {
                    open.push((level, n.saturating_add(1)));
                    n
                }
            };
            if number != n {
                let from = out.len() + p.indent;
                let cut = p.len - p.indent;
                let with = Marker::Number(number, c).text();
                for end in [&mut sel.start, &mut sel.end] {
                    if *end >= from + cut {
                        *end = *end - cut + with.len();
                    }
                }
                out.push_str(&line[..p.indent]);
                out.push_str(&with);
                out.push_str(&line[p.len..]);
                continue;
            }
        } else if p.marker.is_list() {
            // A bullet at the same level ends the numbered list there.
            open.retain(|(l, _)| *l != level);
        }
        out.push_str(line);
    }
    Edited {
        text: out,
        selection: sel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_inside_a_letter_are_moved_back() {
        let text = "abé\nçà";
        // Byte 3 is inside « é », byte 6 inside « ç ».
        assert_eq!(line_at(text, 3), 0..4);
        assert_eq!(line_at(text, 6), 5..9);
        assert_eq!(line_at(text, 99), 5..9);
        assert!(enter(text, 6).is_none());
        assert!(typed(text, 7).is_none());
        let _ = wrap(text, 3..6, "**");
        let _ = set_marker(text, 3..7, Marker::Quote);
        let _ = insert_rule(text, 7);
    }

    /// "ab|c" → ("abc", 2).
    fn at(s: &str) -> (String, usize) {
        let i = s.find('|').expect("cursor");
        (s.replace('|', ""), i)
    }

    /// Text with its cursor (or selection) shown.
    fn shown(e: Edited) -> String {
        let mut s = e.text;
        s.insert(e.selection.end, '|');
        if e.selection.start != e.selection.end {
            s.insert(e.selection.start, '|');
        }
        s
    }

    fn do_enter(s: &str) -> Option<String> {
        let (text, i) = at(s);
        enter(&text, i).map(shown)
    }

    fn do_backspace(s: &str) -> Option<String> {
        let (text, i) = at(s);
        backspace(&text, i).map(shown)
    }

    #[test]
    fn prefixes() {
        let p = |l: &str| (prefix(l).indent, prefix(l).marker, prefix(l).len);
        assert_eq!(p("- a"), (0, Marker::Bullet('-'), 2));
        assert_eq!(p("  • é"), (2, Marker::Bullet('•'), 6));
        assert_eq!(p("12) a"), (0, Marker::Number(12, ')'), 4));
        assert_eq!(p("- [x] a"), (0, Marker::Task(true), 6));
        assert_eq!(p("> a"), (0, Marker::Quote, 2));
        assert_eq!(p("## a"), (0, Marker::Heading(2), 3));
        assert_eq!(p("2026. Une année"), (0, Marker::None, 0));
        assert_eq!(p("-a"), (0, Marker::None, 0));
        assert_eq!(p("#tag"), (0, Marker::None, 0));
        assert_eq!(p(""), (0, Marker::None, 0));
    }

    #[test]
    fn return_continues_lists() {
        assert_eq!(do_enter("- a|").as_deref(), Some("- a\n- |"));
        assert_eq!(do_enter("1. a|").as_deref(), Some("1. a\n2. |"));
        assert_eq!(do_enter("  9) é|").as_deref(), Some("  9) é\n  10) |"));
        assert_eq!(do_enter("- [x] a|").as_deref(), Some("- [x] a\n- [ ] |"));
        assert_eq!(do_enter("> a|").as_deref(), Some("> a\n> |"));
        assert_eq!(do_enter("- un |deux").as_deref(), Some("- un\n- |deux"));
        // Elsewhere, an ordinary new line.
        assert_eq!(do_enter("texte|"), None);
        assert_eq!(do_enter("|- a"), None);
        assert_eq!(do_enter("# titre|"), None);
    }

    #[test]
    fn return_in_the_middle_renumbers() {
        assert_eq!(
            do_enter("1. a|\n2. b\n3. c").as_deref(),
            Some("1. a\n2. |\n3. b\n4. c")
        );
    }

    #[test]
    fn return_on_an_empty_item_leaves_the_list() {
        assert_eq!(do_enter("- a\n- |").as_deref(), Some("- a\n|"));
        assert_eq!(do_enter("- a\n  - |").as_deref(), Some("- a\n- |"));
        assert_eq!(do_enter("> |").as_deref(), Some("|"));
    }

    #[test]
    fn backspace_removes_the_marker() {
        assert_eq!(do_backspace("- |a").as_deref(), Some("|a"));
        assert_eq!(do_backspace("  - [ ] |a").as_deref(), Some("- [ ] |a"));
        assert_eq!(do_backspace("# |a").as_deref(), Some("|a"));
        assert_eq!(do_backspace("- a|"), None);
        assert_eq!(do_backspace("a|"), None);
    }

    #[test]
    fn tab_changes_the_level() {
        let (t, i) = at("1. a\n2. b|\n3. c");
        let once = indent(&t, i..i, false).expect("list");
        assert_eq!(shown(once.clone()), "1. a\n  2. b|\n2. c");
        let back = indent(&once.text, once.selection, true).expect("list");
        assert_eq!(shown(back), "1. a\n2. b|\n3. c");
        assert_eq!(indent("texte", 2..2, false), None);
        // Several lines at once.
        let e = indent("- a\n- b", 0..7, false).expect("list");
        assert_eq!(e.text, "  - a\n  - b");
        assert_eq!(e.selection, 2..11);
    }

    #[test]
    fn toolbar_sets_and_removes_markers() {
        let e = set_marker("un\ndeux\n\ntrois", 0..14, Marker::Number(1, '.'));
        assert_eq!(e.text, "1. un\n2. deux\n\n3. trois");
        let back = set_marker(&e.text, 0..e.text.len(), Marker::Number(1, '.'));
        assert_eq!(back.text, "un\ndeux\n\ntrois");
        // One marker replaces another, the indentation stays.
        let e = set_marker("  - a", 5..5, Marker::Task(false));
        assert_eq!(shown(e), "  - [ ] a|");
        let e = set_marker("- a", 3..3, Marker::Heading(2));
        assert_eq!(shown(e), "## a|");
        assert_eq!(set_marker("## a", 4..4, Marker::Heading(1)).text, "# a");
        // An empty line too.
        assert_eq!(shown(set_marker("", 0..0, Marker::Bullet('-'))), "- |");
    }

    #[test]
    fn toolbar_wraps_and_unwraps() {
        assert_eq!(shown(wrap("un mot", 3..6, "**")), "un **|mot|**");
        assert_eq!(shown(wrap("un **mot**", 5..8, "**")), "un |mot|");
        // The word under the cursor; none: between the marks.
        assert_eq!(wrap("un été là", 5..5, "*").text, "un *été* là");
        assert_eq!(shown(wrap("a ", 2..2, "**")), "a **|**");
        // Italic inside bold keeps the bold.
        assert_eq!(wrap("**mot**", 2..5, "*").text, "***mot***");
        assert_eq!(wrap("***mot***", 3..6, "*").text, "**mot**");
        assert_eq!(shown(wrap("un mot ", 3..7, "**")), "un **|mot|** ");
    }

    #[test]
    fn separators() {
        assert_eq!(shown(insert_rule("abc", 1)), "abc\n---\n|");
        assert_eq!(shown(insert_rule("", 0)), "---\n|");
        assert_eq!(shown(insert_rule("abc\nsuite", 3)), "abc\n---\n|suite");
        assert!(is_rule("---") && is_rule(" ***** ") && !is_rule("--") && !is_rule("- -x"));
    }

    #[test]
    fn check_boxes() {
        assert_eq!(toggle_task("a\n- [ ] b", 8).as_deref(), Some("a\n- [x] b"));
        assert_eq!(toggle_task("- [x] b", 0).as_deref(), Some("- [ ] b"));
        assert_eq!(toggle_task("- b", 1), None);
        let (t, i) = at("a\n[] |");
        assert_eq!(typed(&t, i).map(shown).as_deref(), Some("a\n- [ ] |"));
        assert_eq!(typed("mot [] ", 7), None);
    }

    #[test]
    fn numbering_follows_each_list() {
        let fix = |s: &str| renumbered(cursor(s.to_owned(), 0)).text;
        assert_eq!(
            fix("1. a\n1. b\n  1. c\n  5. d\n9. e"),
            "1. a\n2. b\n  1. c\n  2. d\n3. e"
        );
        // A list may start elsewhere, and a blank line starts another one.
        assert_eq!(fix("4. a\n4. b\n\n1. c"), "4. a\n5. b\n\n1. c");
        assert_eq!(fix("1. a\n- b\n1. c"), "1. a\n- b\n1. c");
        // Ten items: the cursor follows the longer number.
        let e = renumbered(Edited {
            text: "9. a\n9. b".into(),
            selection: 9..9,
        });
        assert_eq!(e.text, "9. a\n10. b");
        assert_eq!(e.selection, 10..10);
    }
}
