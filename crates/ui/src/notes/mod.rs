//! The user's meeting notes: one text per meeting, shared by the main window and the floating
//! panel (typed in one, shown in the other at once), and the editor that shows it.

pub mod edit;
mod layout;

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use cv_domain::MeetingId;
use cv_storage::Storage;
use egui::text::{CCursor, CCursorRange};
use egui::{Id, Key, Modifiers, RichText, Stroke, TextEdit, Ui, vec2};

use crate::app::CraftApp;
use crate::theme::{self, Tokens, size, space};
use edit::{Edited, Marker};

/// The notes are saved this long after the last change.
const SAVE_DELAY: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
struct Doc {
    text: String,
    saved: String,
    changed: Option<Instant>,
    /// Data version the stored text was last looked at.
    version: u64,
}

/// The notes being shown somewhere, by meeting.
#[derive(Debug, Default)]
pub struct Notes {
    docs: HashMap<MeetingId, Doc>,
}

impl Notes {
    /// The notes of `id`, loaded the first time and followed while the user has not typed.
    pub fn text(&mut self, storage: &Storage, id: MeetingId, version: u64) -> &mut String {
        let known = self.docs.contains_key(&id);
        let doc = self.docs.entry(id).or_default();
        if (!known || doc.version != version) && doc.text == doc.saved {
            if let Ok(meeting) = storage.get_meeting(id) {
                doc.text = meeting.my_notes;
                doc.saved = doc.text.clone();
            }
            doc.version = version;
        }
        &mut doc.text
    }

    /// Remembers that the notes of `id` were edited.
    fn touch(&mut self, id: MeetingId) {
        if let Some(doc) = self.docs.get_mut(&id) {
            doc.changed = Some(Instant::now());
        }
    }

    /// Saves what was not changed for a moment. Returns the time until the next save, and
    /// whether a save failed.
    fn save_due(&mut self, storage: &Storage) -> (Option<Duration>, bool) {
        let mut next: Option<Duration> = None;
        let mut failed = false;
        for (id, doc) in &mut self.docs {
            let Some(changed) = doc.changed else {
                continue;
            };
            let age = changed.elapsed();
            if age < SAVE_DELAY {
                let left = SAVE_DELAY - age;
                next = Some(next.map_or(left, |n| n.min(left)));
                continue;
            }
            doc.changed = None;
            if doc.text == doc.saved {
                continue;
            }
            if storage.update_my_notes(*id, &doc.text).is_ok() {
                doc.saved = doc.text.clone();
            } else {
                failed = true;
            }
        }
        (next, failed)
    }
}

impl CraftApp {
    /// Saves the notes a moment after the last change. Call once per frame, wherever the notes
    /// are typed (main window or floating panel).
    pub fn save_notes(&mut self, ctx: &egui::Context) {
        let (next, failed) = self.notes.save_due(&self.shared.storage);
        if let Some(next) = next {
            ctx.request_repaint_after(next + Duration::from_millis(10));
        }
        if failed {
            self.notice = Some(self.t("common-error-generic"));
        }
    }

    /// The notes of a meeting as they are now (typed but not saved yet included).
    pub fn notes_text(&mut self, id: MeetingId) -> String {
        let version = self.state.data_version;
        self.notes.text(&self.shared.storage, id, version).clone()
    }
}

fn byte_of(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(b, _)| b)
}

fn char_of(text: &str, byte: usize) -> usize {
    text.get(..byte).unwrap_or(text).chars().count()
}

/// Buttons of the toolbar: what they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Line(Marker),
    Wrap(&'static str),
    Rule,
}

/// Toolbar: label, text key of the hint, shortcut shown in the hint, action.
const TOOLS: [(&str, &str, &str, Tool); 9] = [
    ("T", "notes-tool-title", "", Tool::Line(Marker::Heading(2))),
    ("B", "notes-tool-bold", "⌘B", Tool::Wrap("**")),
    ("I", "notes-tool-italic", "⌘I", Tool::Wrap("*")),
    ("S", "notes-tool-strike", "", Tool::Wrap("~~")),
    (
        "•",
        "notes-tool-bullets",
        "⇧⌘8",
        Tool::Line(Marker::Bullet('-')),
    ),
    (
        "1.",
        "notes-tool-numbers",
        "⇧⌘7",
        Tool::Line(Marker::Number(1, '.')),
    ),
    (
        "☐",
        "notes-tool-tasks",
        "⇧⌘9",
        Tool::Line(Marker::Task(false)),
    ),
    ("❝", "notes-tool-quote", "", Tool::Line(Marker::Quote)),
    ("—", "notes-tool-rule", "", Tool::Rule),
];

fn apply(tool: Tool, text: &str, sel: Range<usize>) -> Edited {
    match tool {
        Tool::Line(marker) => edit::set_marker(text, sel, marker),
        Tool::Wrap(mark) => edit::wrap(text, sel, mark),
        Tool::Rule => edit::insert_rule(text, sel.end),
    }
}

/// Shortcut pressed in the editor, if any.
fn shortcut(ui: &Ui) -> Option<Tool> {
    let keys = [
        (false, Key::B, Tool::Wrap("**")),
        (false, Key::I, Tool::Wrap("*")),
        (true, Key::Num7, Tool::Line(Marker::Number(1, '.'))),
        (true, Key::Num8, Tool::Line(Marker::Bullet('-'))),
        (true, Key::Num9, Tool::Line(Marker::Task(false))),
    ];
    ui.input_mut(|i| {
        let mut found = None;
        i.events.retain(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            // Digits by position: on a French keyboard the key gives another character.
            let tool = keys.iter().find(|(shift, k, _)| {
                let same = key == k || (*shift && *physical_key == Some(*k));
                same && modifiers.command && modifiers.shift == *shift && !modifiers.alt
            });
            if let Some((_, _, tool)) = tool {
                found = Some(*tool);
            }
            tool.is_none()
        });
        found
    })
}

/// Return, Tab and Backspace where they mean something in a list or a quote. The key is
/// consumed only then.
fn smart_key(ui: &Ui, text: &str, sel: &Range<usize>) -> Option<Edited> {
    let pressed = |m: Modifiers, k: Key| {
        ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. }
                    if *key == k && modifiers.matches_exact(m))
            })
        })
    };
    let consume = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
    if sel.is_empty() && pressed(Modifiers::NONE, Key::Enter) {
        let edited = edit::enter(text, sel.start)?;
        consume(Modifiers::NONE, Key::Enter);
        return Some(edited);
    }
    if sel.is_empty() && pressed(Modifiers::NONE, Key::Backspace) {
        let edited = edit::backspace(text, sel.start)?;
        consume(Modifiers::NONE, Key::Backspace);
        return Some(edited);
    }
    for (m, out) in [(Modifiers::NONE, false), (Modifiers::SHIFT, true)] {
        if pressed(m, Key::Tab) {
            let edited = edit::indent(text, sel.clone(), out)?;
            consume(m, Key::Tab);
            return Some(edited);
        }
    }
    None
}

/// Moves the text cursor of the editor.
fn set_selection(ui: &Ui, id: Id, text: &str, sel: &Range<usize>) {
    let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(char_of(text, sel.start)),
        CCursor::new(char_of(text, sel.end)),
    )));
    TextEdit::store_state(ui.ctx(), id, state);
}

/// The selection of the editor, in bytes.
fn selection(ui: &Ui, id: Id, text: &str) -> Option<Range<usize>> {
    let range = TextEdit::load_state(ui.ctx(), id)?.cursor.char_range()?;
    let [a, b] = range.sorted_cursors();
    Some(byte_of(text, a.index.0)..byte_of(text, b.index.0))
}

/// Draws the toolbar; returns the tool clicked.
fn toolbar(ui: &mut Ui, app: &CraftApp, t: &Tokens) -> Option<Tool> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        for (label, key, keys, tool) in TOOLS {
            let mut text = RichText::new(label).size(size::BODY).color(t.ink);
            text = match label {
                "B" => text.family(theme::bold()),
                "T" => text.font(egui::FontId::new(size::BODY + 3.0, theme::serif())),
                "I" => text.italics(),
                "S" => text.strikethrough(),
                _ => text.family(theme::semibold()),
            };
            let name = app.t(key);
            let hint = if keys.is_empty() {
                name.clone()
            } else {
                format!("{name}  {keys}")
            };
            let button = egui::Button::new(text)
                .fill(t.surface_alt)
                .stroke(Stroke::NONE)
                .corner_radius(10)
                .min_size(vec2(34.0, 30.0));
            let response = ui.add(button).on_hover_text(hint);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, &name)
            });
            if response.clicked() {
                clicked = Some(tool);
            }
        }
    });
    clicked
}

/// The notes editor of a meeting. `place` tells the two editors (main window, panel) apart.
pub fn editor(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, id: MeetingId, place: &str) {
    let edit_id = Id::unique(("notes-editor", place, id.0));
    let version = app.state.data_version;
    let hint = app.t("meetings-notes-hint");
    let tool = toolbar(ui, app, t);
    ui.add_space(space::XS);

    let mut text = std::mem::take(app.notes.text(&app.shared.storage, id, version));
    let before = text.clone();
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let sel = selection(ui, edit_id, &text);

    // Toolbar, shortcuts and list keys act before the text field sees them.
    let end = text.len();
    let change = if let Some(tool) = tool {
        Some(apply(tool, &text, sel.clone().unwrap_or(end..end)))
    } else if focused && let Some(sel) = &sel {
        match shortcut(ui) {
            Some(tool) => Some(apply(tool, &text, sel.clone())),
            None => smart_key(ui, &text, sel),
        }
    } else {
        None
    };
    if let Some(edited) = change {
        text = edited.text;
        set_selection(ui, edit_id, &text, &edited.selection);
        ui.memory_mut(|m| m.request_focus(edit_id));
    }

    let active = (focused || tool.is_some())
        .then(|| selection(ui, edit_id, &text))
        .flatten();
    // The line of the cursor before typing, measured in the text of that moment (typing can
    // shift what follows, so the old offset means nothing in the new text).
    let active_line = active.as_ref().map(|a| edit::line_at(&text, a.end));
    let lines_before = text.matches('\n').count();
    let tokens = *t;
    let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = layout::job(buffer.as_str(), active.as_ref(), &tokens);
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let height = (ui.available_height() - space::S).max(80.0);
    let scroll = egui::ScrollArea::vertical()
        .id_salt(("notes-scroll", place, id.0))
        .max_height(height)
        .auto_shrink([false, false]);
    let output = scroll
        .show(ui, |ui| {
            TextEdit::multiline(&mut text)
                .id(edit_id)
                .hint_text(hint)
                .lock_focus(true)
                .desired_width(f32::INFINITY)
                .min_size(vec2(0.0, height))
                .layouter(&mut layouter)
                .show(ui)
        })
        .inner;

    let laid_out = text.clone();
    if output.response.changed() {
        // Numbers follow when lines were added or removed; `[] ` becomes a check box.
        let at = output
            .cursor_range
            .map_or(text.len(), |r| byte_of(&text, r.primary.index.0));
        let fixed = edit::typed(&text, at).or_else(|| {
            (text.matches('\n').count() != lines_before).then(|| {
                edit::renumbered(Edited {
                    text: text.clone(),
                    selection: at..at,
                })
            })
        });
        if let Some(edited) = fixed
            && edited.text != text
        {
            text = edited.text;
            set_selection(ui, edit_id, &text, &edited.selection);
        }
    }
    let painted = layout::Painted {
        galley: &output.galley,
        pos: output.galley_pos,
        clip: output.response.rect.intersect(ui.clip_rect()),
        right: output.response.rect.right() - space::M,
    };
    // The decorations follow the text that was laid out, not the fix-up above.
    layout::decorate(ui, t, &laid_out, active.as_ref(), &painted);

    // A click on a check box checks it.
    if output.response.clicked()
        && laid_out == text
        && let Some(pos) = output.response.interact_pointer_pos()
        && let Some(byte) = layout::task_under(&text, &painted, pos)
        && let Some(toggled) = edit::toggle_task(&text, byte)
    {
        text = toggled;
    }

    // The line being edited shows its punctuation: redraw when the cursor changed lines.
    let now = output
        .cursor_range
        .filter(|_| output.response.has_focus())
        .map(|r| byte_of(&text, r.primary.index.0));
    if now.map(|b| edit::line_at(&text, b)) != active_line {
        ui.ctx().request_repaint();
    }

    let changed = text != before;
    *app.notes.text(&app.shared.storage, id, version) = text;
    if changed {
        app.notes.touch(id);
        // The other editor shows the change at once.
        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::app::SharedState;
    use cv_i18n::Lang;
    use cv_storage::{AppPaths, NewMeeting};
    use std::sync::{Arc, OnceLock, RwLock};

    struct Bench {
        app: CraftApp,
        ctx: egui::Context,
        id: MeetingId,
        _dir: tempfile::TempDir,
    }

    impl Bench {
        fn new(notes: &str) -> Self {
            let dir = tempfile::tempdir().expect("tmp");
            let paths = AppPaths::new(dir.path());
            paths.ensure_dirs().expect("dirs");
            let storage = Arc::new(Storage::open(&paths).expect("db"));
            let id = storage
                .create_meeting(NewMeeting {
                    title: "t".into(),
                    started_at_ms: 1,
                })
                .expect("meeting");
            storage.update_my_notes(id, notes).expect("notes");
            let (commands, _) = crossbeam_channel::unbounded();
            let app = CraftApp::new(crate::UiContext {
                storage,
                paths,
                state: SharedState::default(),
                commands,
                settings: Arc::new(RwLock::new(cv_domain::Settings::default())),
                egui_slot: Arc::new(OnceLock::new()),
                system_language: Lang::Fr,
                app_version: "test",
            })
            .expect("app");
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let mut bench = Self {
                app,
                ctx,
                id,
                _dir: dir,
            };
            bench.frame(Vec::new());
            bench
        }

        fn edit_id(&self, place: &str) -> Id {
            Id::unique(("notes-editor", place, self.id.0))
        }

        /// One frame with both editors, like the main window and the floating panel.
        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1000.0, 900.0),
                )),
                focused: true,
                events,
                ..Default::default()
            };
            let (app, id) = (&mut self.app, self.id);
            let mut output = self.ctx.clone().run_ui(input, |ui| {
                let t = theme::tokens(ui.ctx());
                for place in ["main", "panel"] {
                    ui.allocate_ui(vec2(900.0, 400.0), |ui| {
                        editor(ui, app, &t, id, place);
                    });
                }
            });
            output.textures_delta.clear();
        }

        fn focus(&mut self, place: &str, at: usize) {
            let id = self.edit_id(place);
            let mut state = TextEdit::load_state(&self.ctx, id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(at))));
            TextEdit::store_state(&self.ctx, id, state);
            self.ctx.memory_mut(|m| m.request_focus(id));
            self.frame(Vec::new());
        }

        fn type_text(&mut self, text: &str) {
            for c in text.chars() {
                self.frame(vec![egui::Event::Text(c.to_string())]);
            }
        }

        fn press(&mut self, key: Key, modifiers: Modifiers) {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            }]);
        }

        fn text(&mut self) -> String {
            self.app.notes_text(self.id)
        }
    }

    #[test]
    fn deleting_an_accented_letter_does_not_crash() {
        // Crash of 7 December 2026: Backspace on « é » followed by other accented letters.
        for place in ["main", "panel"] {
            let mut b = Bench::new("aébé et ça");
            b.focus(place, 2);
            b.press(Key::Backspace, Modifiers::NONE);
            assert_eq!(b.text(), "abé et ça");
            // Accented letters and an emoji typed and deleted before other accented letters.
            b.focus(place, 0);
            b.type_text("à");
            b.press(Key::Backspace, Modifiers::NONE);
            b.type_text("😀é");
            assert_eq!(b.text(), "😀éabé et ça");
        }
    }

    #[test]
    fn typing_a_list() {
        let mut b = Bench::new("");
        b.focus("main", 0);
        b.type_text("- un");
        b.press(Key::Enter, Modifiers::NONE);
        b.type_text("deux");
        b.press(Key::Enter, Modifiers::NONE);
        b.press(Key::Tab, Modifiers::NONE);
        b.type_text("sous");
        assert_eq!(b.text(), "- un\n- deux\n  - sous");
        b.press(Key::Enter, Modifiers::NONE);
        b.press(Key::Enter, Modifiers::NONE);
        b.press(Key::Enter, Modifiers::NONE);
        b.type_text("1. a");
        b.press(Key::Enter, Modifiers::NONE);
        b.type_text("b");
        assert_eq!(b.text(), "- un\n- deux\n  - sous\n1. a\n2. b");
    }

    #[test]
    fn shortcuts_and_check_boxes() {
        let mut b = Bench::new("mot");
        b.focus("main", 1);
        b.press(Key::B, Modifiers::COMMAND | Modifiers::MAC_CMD);
        assert_eq!(b.text(), "**mot**");
        b.press(Key::B, Modifiers::COMMAND | Modifiers::MAC_CMD);
        assert_eq!(b.text(), "mot");
        b.press(
            Key::Num9,
            Modifiers::COMMAND | Modifiers::MAC_CMD | Modifiers::SHIFT,
        );
        assert_eq!(b.text(), "- [ ] mot");
        let mut b = Bench::new("");
        b.focus("panel", 0);
        b.type_text("[] fait");
        assert_eq!(b.text(), "- [ ] fait");
    }

    #[test]
    fn plain_return_and_backspace_still_work() {
        let mut b = Bench::new("ab");
        b.focus("main", 2);
        b.press(Key::Enter, Modifiers::NONE);
        b.type_text("c");
        assert_eq!(b.text(), "ab\nc");
        b.press(Key::Backspace, Modifiers::NONE);
        b.press(Key::Backspace, Modifiers::NONE);
        assert_eq!(b.text(), "ab");
    }

    #[test]
    fn both_editors_share_the_text_and_it_is_saved() {
        let mut b = Bench::new("début");
        b.focus("panel", 5);
        b.type_text(" panneau");
        b.focus("main", 13);
        b.type_text(" app");
        assert_eq!(b.text(), "début panneau app");
        b.app.save_notes(&b.ctx.clone());
        std::thread::sleep(SAVE_DELAY + Duration::from_millis(20));
        b.app.save_notes(&b.ctx.clone());
        let stored = b.app.shared.storage.get_meeting(b.id).expect("m").my_notes;
        assert_eq!(stored, "début panneau app");
        // A change made elsewhere (merge, restore) shows once nothing is being typed.
        b.app
            .shared
            .storage
            .update_my_notes(b.id, "ailleurs")
            .expect("notes");
        b.app.state.data_version += 1;
        assert_eq!(b.text(), "ailleurs");
    }
}
