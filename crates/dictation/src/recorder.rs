//! Recording a new dictation shortcut from raw key events.
//!
//! Accepted: a key with ⌘ / ⌥ / ⌃ / fn (⇧ may be added), a function key F1–F20 alone, or a
//! right-hand modifier (⌘ ⌥ ⌃) or fn pressed and released alone. Refused: a plain key (it would
//! block typing), left-hand modifiers or ⇧ alone (they are part of everyday shortcuts and
//! typing), and combinations macOS uses itself. Esc alone cancels.

use cv_domain::app::ShortcutRejection;
use cv_domain::settings::{Hotkey, Modifiers};
use cv_platform_macos::hotkey::{KeyEvent, KeyKind, KeyModifiers};

const ESCAPE: u16 = 53;
const SPACE: u16 = 49;
const TAB: u16 = 48;

/// Function keys F1–F20.
const F_KEYS: [u16; 20] = [
    122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
];
/// Keys for which macOS sets the fn flag by itself (function keys, arrows, navigation).
const FN_FLAGGED: [u16; 10] = [123, 124, 125, 126, 115, 119, 116, 121, 117, 114];

/// Result of a capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderOutcome {
    Captured(Hotkey),
    Rejected(ShortcutRejection),
    Cancelled,
}

/// State of one capture session.
#[derive(Debug, Default, Clone)]
pub struct ShortcutRecorder {
    /// Modifier key pressed alone so far (candidate for a modifier-only shortcut).
    lone_modifier: Option<u16>,
}

fn modifier_flag(code: u16, m: &KeyModifiers) -> Option<bool> {
    match code {
        54 | 55 => Some(m.command),
        56 | 60 => Some(m.shift),
        58 | 61 => Some(m.option),
        59 | 62 => Some(m.control),
        63 => Some(m.function),
        _ => None,
    }
}

fn any_modifier(m: &KeyModifiers) -> bool {
    m.command || m.option || m.control || m.shift || m.function
}

fn to_modifiers(m: &KeyModifiers, ignore_fn: bool) -> Modifiers {
    Modifiers {
        option: m.option,
        command: m.command,
        control: m.control,
        shift: m.shift,
        function: m.function && !ignore_fn,
    }
}

fn reserved(code: u16, m: &Modifiers) -> bool {
    let only = |cmd: bool, opt: bool, ctl: bool, sft: bool| {
        m.command == cmd && m.option == opt && m.control == ctl && m.shift == sft
    };
    match code {
        // Spotlight, app switcher, quit, close, hide, minimise, window cycling.
        SPACE | TAB | 12 | 13 | 4 | 46 | 50 if only(true, false, false, false) => true,
        // Input source switching.
        SPACE if only(false, false, true, false) || only(false, true, true, false) => true,
        // Force quit, screenshots.
        ESCAPE if only(true, true, false, false) => true,
        20 | 21 | 23 if only(true, false, false, true) => true,
        _ => false,
    }
}

impl ShortcutRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one key event; returns the outcome when the capture is finished.
    pub fn on_event(&mut self, ev: KeyEvent) -> Option<RecorderOutcome> {
        match ev.kind {
            KeyKind::FlagsChanged => {
                let pressed = modifier_flag(ev.key_code, &ev.modifiers)?;
                if pressed {
                    // Another modifier already held: not a lone modifier any more.
                    let others = KeyModifiers { ..ev.modifiers };
                    let count = [
                        others.command,
                        others.option,
                        others.control,
                        others.shift,
                        others.function,
                    ]
                    .iter()
                    .filter(|b| **b)
                    .count();
                    self.lone_modifier = (count == 1).then_some(ev.key_code);
                    None
                } else if self.lone_modifier == Some(ev.key_code) {
                    self.lone_modifier = None;
                    Some(match ev.key_code {
                        54 | 61 | 62 | 63 => RecorderOutcome::Captured(Hotkey {
                            key_code: ev.key_code,
                            modifiers: Modifiers::default(),
                        }),
                        _ => RecorderOutcome::Rejected(ShortcutRejection::Reserved),
                    })
                } else {
                    None
                }
            }
            KeyKind::Up => None,
            KeyKind::Down if ev.is_repeat => None,
            KeyKind::Down => {
                self.lone_modifier = None;
                if ev.key_code == ESCAPE && !any_modifier(&ev.modifiers) {
                    return Some(RecorderOutcome::Cancelled);
                }
                let auto_fn = F_KEYS.contains(&ev.key_code) || FN_FLAGGED.contains(&ev.key_code);
                let modifiers = to_modifiers(&ev.modifiers, auto_fn);
                let real_modifier = modifiers.command
                    || modifiers.option
                    || modifiers.control
                    || modifiers.function;
                if !real_modifier && !F_KEYS.contains(&ev.key_code) {
                    return Some(RecorderOutcome::Rejected(ShortcutRejection::NeedsModifier));
                }
                if reserved(ev.key_code, &modifiers) {
                    return Some(RecorderOutcome::Rejected(ShortcutRejection::Reserved));
                }
                // Keep the fn flag macOS adds to these keys, so the shortcut matches at runtime.
                let stored = to_modifiers(&ev.modifiers, false);
                Some(RecorderOutcome::Captured(Hotkey {
                    key_code: ev.key_code,
                    modifiers: stored,
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(cmd: bool, opt: bool, ctl: bool, sft: bool, fun: bool) -> KeyModifiers {
        KeyModifiers {
            command: cmd,
            option: opt,
            control: ctl,
            shift: sft,
            function: fun,
        }
    }
    fn down(code: u16, m: KeyModifiers) -> KeyEvent {
        KeyEvent {
            kind: KeyKind::Down,
            key_code: code,
            modifiers: m,
            is_repeat: false,
        }
    }
    fn flags(code: u16, m: KeyModifiers) -> KeyEvent {
        KeyEvent {
            kind: KeyKind::FlagsChanged,
            key_code: code,
            modifiers: m,
            is_repeat: false,
        }
    }
    fn captured(out: Option<RecorderOutcome>) -> Hotkey {
        match out {
            Some(RecorderOutcome::Captured(h)) => Some(h),
            _ => None,
        }
        .expect("a captured shortcut")
    }
    fn none() -> KeyModifiers {
        KeyModifiers::default()
    }

    #[test]
    fn combination_with_modifier_is_captured() {
        let mut r = ShortcutRecorder::new();
        let out = r.on_event(down(2, mods(false, true, true, false, false)));
        let h = captured(out);
        assert_eq!(h.key_code, 2);
        assert!(h.modifiers.option && h.modifiers.control && !h.modifiers.command);
    }

    #[test]
    fn plain_key_needs_a_modifier() {
        let mut r = ShortcutRecorder::new();
        assert_eq!(
            r.on_event(down(0, none())),
            Some(RecorderOutcome::Rejected(ShortcutRejection::NeedsModifier))
        );
        // Shift alone does not count.
        assert_eq!(
            r.on_event(down(0, mods(false, false, false, true, false))),
            Some(RecorderOutcome::Rejected(ShortcutRejection::NeedsModifier))
        );
        // Arrows get the fn flag from macOS: still not enough.
        assert_eq!(
            r.on_event(down(123, mods(false, false, false, false, true))),
            Some(RecorderOutcome::Rejected(ShortcutRejection::NeedsModifier))
        );
    }

    #[test]
    fn function_key_alone_is_accepted_and_keeps_fn_flag() {
        let mut r = ShortcutRecorder::new();
        let out = r.on_event(down(96, mods(false, false, false, false, true)));
        let h = captured(out);
        assert_eq!(h.key_code, 96);
        assert!(
            h.modifiers.function,
            "matches the events macOS sends for F5"
        );
    }

    #[test]
    fn macos_shortcuts_are_reserved() {
        let mut r = ShortcutRecorder::new();
        for (code, m) in [
            (SPACE, mods(true, false, false, false, false)),
            (TAB, mods(true, false, false, false, false)),
            (12, mods(true, false, false, false, false)),
            (SPACE, mods(false, false, true, false, false)),
            (21, mods(true, false, false, true, false)),
        ] {
            assert_eq!(
                r.on_event(down(code, m)),
                Some(RecorderOutcome::Rejected(ShortcutRejection::Reserved)),
                "code {code}"
            );
        }
        // ⌥ Space (the default) is fine.
        assert!(matches!(
            r.on_event(down(SPACE, mods(false, true, false, false, false))),
            Some(RecorderOutcome::Captured(_))
        ));
    }

    #[test]
    fn right_option_alone_is_captured() {
        let mut r = ShortcutRecorder::new();
        assert_eq!(
            r.on_event(flags(61, mods(false, true, false, false, false))),
            None
        );
        let out = r.on_event(flags(61, none()));
        assert_eq!(
            out,
            Some(RecorderOutcome::Captured(Hotkey {
                key_code: 61,
                modifiers: Modifiers::default()
            }))
        );
    }

    #[test]
    fn fn_alone_is_captured_but_left_modifiers_and_shift_are_not() {
        let mut r = ShortcutRecorder::new();
        r.on_event(flags(63, mods(false, false, false, false, true)));
        assert!(matches!(
            r.on_event(flags(63, none())),
            Some(RecorderOutcome::Captured(_))
        ));
        for (code, m) in [
            (58, mods(false, true, false, false, false)),
            (55, mods(true, false, false, false, false)),
            (56, mods(false, false, false, true, false)),
        ] {
            r.on_event(flags(code, m));
            assert_eq!(
                r.on_event(flags(code, none())),
                Some(RecorderOutcome::Rejected(ShortcutRejection::Reserved)),
                "code {code}"
            );
        }
    }

    #[test]
    fn modifier_then_key_is_a_combination_not_a_lone_modifier() {
        let mut r = ShortcutRecorder::new();
        r.on_event(flags(61, mods(false, true, false, false, false)));
        let out = r.on_event(down(2, mods(false, true, false, false, false)));
        assert!(matches!(
            out,
            Some(RecorderOutcome::Captured(Hotkey { key_code: 2, .. }))
        ));
        // Releasing ⌥ afterwards does nothing.
        assert_eq!(r.on_event(flags(61, none())), None);
    }

    #[test]
    fn two_modifiers_released_are_not_a_lone_modifier() {
        let mut r = ShortcutRecorder::new();
        r.on_event(flags(61, mods(false, true, false, false, false)));
        r.on_event(flags(62, mods(false, true, true, false, false)));
        assert_eq!(
            r.on_event(flags(62, mods(false, true, false, false, false))),
            None
        );
    }

    #[test]
    fn escape_cancels_and_repeats_are_ignored() {
        let mut r = ShortcutRecorder::new();
        let mut rep = down(2, mods(false, true, false, false, false));
        rep.is_repeat = true;
        assert_eq!(r.on_event(rep), None);
        assert_eq!(
            r.on_event(down(ESCAPE, none())),
            Some(RecorderOutcome::Cancelled)
        );
    }
}
