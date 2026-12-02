//! Hotkey state machine (pure): turns raw key events into dictation actions.

use cv_domain::settings::{Hotkey, HotkeyMode, Modifiers};
use cv_platform_macos::hotkey::{KeyEvent, KeyKind, KeyModifiers};

/// Hold duration from which a release means "stop" in `HoldOrTap` mode.
pub const HOLD_THRESHOLD_MS: u64 = 300;
/// `HoldOnly`: a second press this soon after a short tap starts a continuous dictation.
pub const DOUBLE_TAP_MS: u64 = 400;
/// Modifier-only shortcut: another key pressed this soon after the start means the user was
/// typing a combination (⌥ + key): the dictation is dropped. Later, what was said is kept.
pub const COMBO_CANCEL_MS: u64 = 1_500;
const ESCAPE: u16 = 53;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Cancel,
}

/// Result of one key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Decision {
    /// The target app must not receive the event.
    pub swallow: bool,
    pub action: Option<Action>,
}

impl Decision {
    const PASS: Self = Self {
        swallow: false,
        action: None,
    };
}

/// Which modifier flag a modifier key code controls.
#[derive(Clone, Copy)]
enum Flag {
    Function,
    Option,
    Command,
    Control,
    Shift,
}

fn modifier_flag(key_code: u16) -> Option<Flag> {
    match key_code {
        63 => Some(Flag::Function),
        58 | 61 => Some(Flag::Option),
        55 | 54 => Some(Flag::Command),
        59 | 62 => Some(Flag::Control),
        56 | 60 => Some(Flag::Shift),
        _ => None,
    }
}

fn flag_set(m: &KeyModifiers, f: Flag) -> bool {
    match f {
        Flag::Function => m.function,
        Flag::Option => m.option,
        Flag::Command => m.command,
        Flag::Control => m.control,
        Flag::Shift => m.shift,
    }
}

fn modifiers_match(required: &Modifiers, held: &KeyModifiers) -> bool {
    required.option == held.option
        && required.command == held.command
        && required.control == held.control
        && required.shift == held.shift
        && required.function == held.function
}

#[derive(Clone, Debug)]
pub struct HotkeyMachine {
    hotkey: Hotkey,
    mode: HotkeyMode,
    /// A session is running (as far as the machine knows).
    recording: bool,
    /// The shortcut is physically held.
    held: bool,
    /// The Down of the shortcut key was swallowed, so its Up must be too.
    swallow_up: bool,
    press_ms: u64,
    /// The current press started the session.
    started_by_press: bool,
    /// The release of the current press must do nothing.
    ignore_release: bool,
    /// `HoldOnly`: end of the last short tap, for the double tap.
    last_tap_ms: Option<u64>,
    /// `HoldOnly`: continuous dictation started by a double tap (the next press stops it).
    latched: bool,
}

impl HotkeyMachine {
    #[must_use]
    pub fn new(hotkey: Hotkey, mode: HotkeyMode) -> Self {
        Self {
            hotkey,
            mode,
            recording: false,
            held: false,
            swallow_up: false,
            press_ms: 0,
            started_by_press: false,
            ignore_release: false,
            last_tap_ms: None,
            latched: false,
        }
    }

    /// Changes the shortcut and mode; any press in progress is forgotten.
    pub fn set_config(&mut self, hotkey: Hotkey, mode: HotkeyMode) {
        self.hotkey = hotkey;
        self.mode = mode;
        self.reset();
        self.swallow_up = false;
    }

    /// The session ended for another reason (error, max duration, cancel from the UI).
    pub fn reset(&mut self) {
        self.recording = false;
        self.held = false;
        self.started_by_press = false;
        self.ignore_release = false;
        self.last_tap_ms = None;
        self.latched = false;
        // `swallow_up` is kept on purpose: the Up of a swallowed Down must not leak.
    }

    #[must_use]
    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn on_event(&mut self, ev: KeyEvent, now_ms: u64) -> Decision {
        if ev.kind == KeyKind::Down && ev.key_code == ESCAPE && !ev.is_repeat && self.recording {
            self.reset();
            // The shortcut may still be held: its Up is swallowed if its Down was.
            return Decision {
                swallow: true,
                action: Some(Action::Cancel),
            };
        }
        match modifier_flag(self.hotkey.key_code) {
            Some(flag) => self.on_modifier_only(flag, ev, now_ms),
            None => self.on_key_combo(ev, now_ms),
        }
    }

    fn on_key_combo(&mut self, ev: KeyEvent, now_ms: u64) -> Decision {
        if ev.key_code != self.hotkey.key_code {
            return Decision::PASS;
        }
        match ev.kind {
            KeyKind::Down if ev.is_repeat => Decision {
                swallow: self.swallow_up,
                action: None,
            },
            KeyKind::Down => {
                if !modifiers_match(&self.hotkey.modifiers, &ev.modifiers) {
                    return Decision::PASS;
                }
                self.swallow_up = true;
                Decision {
                    swallow: true,
                    action: self.press(now_ms),
                }
            }
            KeyKind::Up => {
                let swallow = self.swallow_up;
                self.swallow_up = false;
                let action = if self.held {
                    self.release(now_ms)
                } else {
                    None
                };
                Decision { swallow, action }
            }
            KeyKind::FlagsChanged => Decision::PASS,
        }
    }

    fn on_modifier_only(&mut self, flag: Flag, ev: KeyEvent, now_ms: u64) -> Decision {
        match ev.kind {
            KeyKind::FlagsChanged if ev.key_code == self.hotkey.key_code => {
                let down = flag_set(&ev.modifiers, flag);
                let action = if down && !self.held {
                    self.press(now_ms)
                } else if !down && self.held {
                    self.release(now_ms)
                } else {
                    None
                };
                Decision {
                    swallow: false,
                    action,
                }
            }
            KeyKind::Down if self.held && !ev.is_repeat => {
                // Another key while the modifier is held: it is a normal combo (fn+F1, ⌥+key).
                // A dictation this press started ends: dropped when it just began, else what
                // was said so far is kept (it must never go on once the key is released).
                let action = if self.started_by_press && self.recording {
                    self.recording = false;
                    self.started_by_press = false;
                    self.latched = false;
                    if now_ms.saturating_sub(self.press_ms) < COMBO_CANCEL_MS {
                        Some(Action::Cancel)
                    } else {
                        Some(Action::Stop)
                    }
                } else {
                    None
                };
                self.last_tap_ms = None;
                // Whatever happened, the rest of this hold is not ours.
                self.ignore_release = true;
                Decision {
                    swallow: false,
                    action,
                }
            }
            _ => Decision::PASS,
        }
    }

    fn press(&mut self, now_ms: u64) -> Option<Action> {
        self.held = true;
        self.press_ms = now_ms;
        self.started_by_press = false;
        self.ignore_release = false;
        match self.mode {
            HotkeyMode::HoldOnly => {
                if self.recording && self.latched {
                    // Continuous dictation: this press stops it.
                    self.recording = false;
                    self.latched = false;
                    self.ignore_release = true;
                    return Some(Action::Stop);
                }
                let double = self
                    .last_tap_ms
                    .take()
                    .is_some_and(|t| now_ms.saturating_sub(t) <= DOUBLE_TAP_MS);
                let action = self.start();
                if double && action.is_some() {
                    self.latched = true;
                    self.ignore_release = true;
                }
                action
            }
            HotkeyMode::Toggle | HotkeyMode::HoldOrTap => {
                if self.recording {
                    self.recording = false;
                    self.ignore_release = true;
                    Some(Action::Stop)
                } else {
                    self.start()
                }
            }
        }
    }

    fn start(&mut self) -> Option<Action> {
        if self.recording {
            return None;
        }
        self.recording = true;
        self.started_by_press = true;
        Some(Action::Start)
    }

    fn release(&mut self, now_ms: u64) -> Option<Action> {
        self.held = false;
        let started = self.started_by_press;
        self.started_by_press = false;
        if std::mem::take(&mut self.ignore_release) {
            return None;
        }
        match self.mode {
            HotkeyMode::Toggle => None,
            HotkeyMode::HoldOnly => {
                if started && now_ms.saturating_sub(self.press_ms) < HOLD_THRESHOLD_MS {
                    // A short tap (too short to keep): maybe the first half of a double tap.
                    self.last_tap_ms = Some(now_ms);
                }
                self.stop_if_recording()
            }
            HotkeyMode::HoldOrTap => {
                if !started {
                    return None;
                }
                if now_ms.saturating_sub(self.press_ms) >= HOLD_THRESHOLD_MS {
                    self.stop_if_recording()
                } else {
                    None // short tap: recording is latched until the next press
                }
            }
        }
    }

    fn stop_if_recording(&mut self) -> Option<Action> {
        if self.recording {
            self.recording = false;
            Some(Action::Stop)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACE: u16 = 49;
    const FN: u16 = 63;

    fn opt() -> KeyModifiers {
        KeyModifiers {
            option: true,
            ..KeyModifiers::default()
        }
    }

    fn ev(kind: KeyKind, key_code: u16, modifiers: KeyModifiers, is_repeat: bool) -> KeyEvent {
        KeyEvent {
            kind,
            key_code,
            modifiers,
            is_repeat,
        }
    }

    fn down(code: u16, m: KeyModifiers) -> KeyEvent {
        ev(KeyKind::Down, code, m, false)
    }
    fn up(code: u16, m: KeyModifiers) -> KeyEvent {
        ev(KeyKind::Up, code, m, false)
    }
    fn repeat(code: u16, m: KeyModifiers) -> KeyEvent {
        ev(KeyKind::Down, code, m, true)
    }
    fn fn_down() -> KeyEvent {
        ev(
            KeyKind::FlagsChanged,
            FN,
            KeyModifiers {
                function: true,
                ..KeyModifiers::default()
            },
            false,
        )
    }
    fn fn_up() -> KeyEvent {
        ev(KeyKind::FlagsChanged, FN, KeyModifiers::default(), false)
    }

    /// ⌥ Space (the default before 0.5; many tests are written with it).
    fn option_space() -> Hotkey {
        Hotkey {
            key_code: SPACE,
            modifiers: Modifiers {
                option: true,
                ..Modifiers::default()
            },
        }
    }

    fn machine(mode: HotkeyMode) -> HotkeyMachine {
        HotkeyMachine::new(option_space(), mode)
    }

    fn fn_machine(mode: HotkeyMode) -> HotkeyMachine {
        HotkeyMachine::new(
            Hotkey {
                key_code: FN,
                modifiers: Modifiers {
                    function: true,
                    ..Modifiers::default()
                },
            },
            mode,
        )
    }

    fn act(m: &mut HotkeyMachine, e: KeyEvent, t: u64) -> Option<Action> {
        m.on_event(e, t).action
    }

    #[test]
    fn hold_only_press_release() {
        let mut m = machine(HotkeyMode::HoldOnly);
        let d = m.on_event(down(SPACE, opt()), 0);
        assert_eq!(d.action, Some(Action::Start));
        assert!(d.swallow);
        // Even a quick release stops.
        let d = m.on_event(up(SPACE, opt()), 50);
        assert_eq!(d.action, Some(Action::Stop));
        assert!(d.swallow);
        assert!(!m.is_recording());
    }

    #[test]
    fn up_ignores_modifiers() {
        let mut m = machine(HotkeyMode::HoldOnly);
        act(&mut m, down(SPACE, opt()), 0);
        // Option released before Space.
        let d = m.on_event(up(SPACE, KeyModifiers::default()), 1000);
        assert_eq!(d.action, Some(Action::Stop));
        assert!(d.swallow);
    }

    #[test]
    fn toggle_mode() {
        let mut m = machine(HotkeyMode::Toggle);
        assert_eq!(act(&mut m, down(SPACE, opt()), 0), Some(Action::Start));
        assert_eq!(act(&mut m, up(SPACE, opt()), 2000), None);
        assert_eq!(act(&mut m, down(SPACE, opt()), 5000), Some(Action::Stop));
        assert_eq!(act(&mut m, up(SPACE, opt()), 5100), None);
        assert_eq!(act(&mut m, down(SPACE, opt()), 6000), Some(Action::Start));
    }

    #[test]
    fn hold_or_tap_long_hold() {
        let mut m = machine(HotkeyMode::HoldOrTap);
        assert_eq!(act(&mut m, down(SPACE, opt()), 1000), Some(Action::Start));
        assert_eq!(act(&mut m, up(SPACE, opt()), 1300), Some(Action::Stop));
        assert!(!m.is_recording());
    }

    #[test]
    fn hold_or_tap_short_tap_latches() {
        let mut m = machine(HotkeyMode::HoldOrTap);
        assert_eq!(act(&mut m, down(SPACE, opt()), 1000), Some(Action::Start));
        assert_eq!(act(&mut m, up(SPACE, opt()), 1299), None);
        assert!(m.is_recording());
        // Next press stops; its release does nothing.
        let d = m.on_event(down(SPACE, opt()), 4000);
        assert_eq!(d.action, Some(Action::Stop));
        assert_eq!(act(&mut m, up(SPACE, opt()), 4600), None);
        assert!(!m.is_recording());
        // And a new cycle works.
        assert_eq!(act(&mut m, down(SPACE, opt()), 5000), Some(Action::Start));
    }

    #[test]
    fn hold_or_tap_latched_then_long_press_stops_once() {
        let mut m = machine(HotkeyMode::HoldOrTap);
        act(&mut m, down(SPACE, opt()), 0);
        act(&mut m, up(SPACE, opt()), 100);
        assert_eq!(act(&mut m, down(SPACE, opt()), 2000), Some(Action::Stop));
        assert_eq!(act(&mut m, up(SPACE, opt()), 3000), None);
    }

    #[test]
    fn extra_modifier_is_not_a_match() {
        let mut m = machine(HotkeyMode::HoldOnly);
        let with_shift = KeyModifiers {
            option: true,
            shift: true,
            ..KeyModifiers::default()
        };
        let d = m.on_event(down(SPACE, with_shift), 0);
        assert_eq!(d, Decision::default());
        let d = m.on_event(up(SPACE, with_shift), 10);
        assert_eq!(d, Decision::default());
        // Missing modifier either.
        let d = m.on_event(down(SPACE, KeyModifiers::default()), 20);
        assert_eq!(d, Decision::default());
        let d = m.on_event(up(SPACE, KeyModifiers::default()), 30);
        assert_eq!(d, Decision::default());
    }

    #[test]
    fn other_keys_pass_through() {
        let mut m = machine(HotkeyMode::HoldOnly);
        assert_eq!(m.on_event(down(0, opt()), 0), Decision::default());
        assert_eq!(m.on_event(up(0, opt()), 1), Decision::default());
    }

    #[test]
    fn escape_cancels_when_recording() {
        let mut m = machine(HotkeyMode::Toggle);
        act(&mut m, down(SPACE, opt()), 0);
        act(&mut m, up(SPACE, opt()), 10);
        let d = m.on_event(down(ESCAPE, KeyModifiers::default()), 500);
        assert_eq!(
            d,
            Decision {
                swallow: true,
                action: Some(Action::Cancel)
            }
        );
        assert!(!m.is_recording());
        // Esc Up is not ours.
        assert_eq!(
            m.on_event(up(ESCAPE, KeyModifiers::default()), 510),
            Decision::default()
        );
    }

    #[test]
    fn escape_when_idle_is_not_swallowed() {
        let mut m = machine(HotkeyMode::HoldOrTap);
        let d = m.on_event(down(ESCAPE, KeyModifiers::default()), 0);
        assert_eq!(d, Decision::default());
    }

    #[test]
    fn escape_while_holding_cancels_and_release_is_swallowed_silently() {
        let mut m = machine(HotkeyMode::HoldOnly);
        act(&mut m, down(SPACE, opt()), 0);
        assert_eq!(act(&mut m, down(ESCAPE, opt()), 500), Some(Action::Cancel));
        let d = m.on_event(up(SPACE, opt()), 900);
        assert!(d.swallow);
        assert_eq!(d.action, None);
        // Not swallowed anymore afterwards.
        assert_eq!(m.on_event(up(SPACE, opt()), 950), Decision::default());
    }

    #[test]
    fn auto_repeat_is_swallowed_without_action() {
        let mut m = machine(HotkeyMode::Toggle);
        act(&mut m, down(SPACE, opt()), 0);
        for t in [500, 530, 560] {
            let d = m.on_event(repeat(SPACE, opt()), t);
            assert_eq!(
                d,
                Decision {
                    swallow: true,
                    action: None
                }
            );
        }
        assert!(m.is_recording());
    }

    #[test]
    fn repeat_of_non_matching_press_passes() {
        let mut m = machine(HotkeyMode::Toggle);
        let d = m.on_event(repeat(SPACE, KeyModifiers::default()), 0);
        assert_eq!(d, Decision::default());
    }

    #[test]
    fn reset_forgets_the_session() {
        let mut m = machine(HotkeyMode::Toggle);
        act(&mut m, down(SPACE, opt()), 0);
        act(&mut m, up(SPACE, opt()), 10);
        assert!(m.is_recording());
        m.reset();
        assert!(!m.is_recording());
        // Next press starts again instead of stopping.
        assert_eq!(act(&mut m, down(SPACE, opt()), 1000), Some(Action::Start));
    }

    #[test]
    fn reset_while_held_keeps_swallowing_the_up() {
        let mut m = machine(HotkeyMode::HoldOnly);
        act(&mut m, down(SPACE, opt()), 0);
        m.reset();
        let d = m.on_event(up(SPACE, opt()), 100);
        assert!(d.swallow);
        assert_eq!(d.action, None);
    }

    #[test]
    fn set_config_switches_shortcut() {
        let mut m = machine(HotkeyMode::HoldOnly);
        m.set_config(
            Hotkey {
                key_code: 2,
                modifiers: Modifiers {
                    command: true,
                    ..Modifiers::default()
                },
            },
            HotkeyMode::Toggle,
        );
        assert_eq!(m.on_event(down(SPACE, opt()), 0), Decision::default());
        let cmd = KeyModifiers {
            command: true,
            ..KeyModifiers::default()
        };
        assert_eq!(act(&mut m, down(2, cmd), 10), Some(Action::Start));
    }

    // ---- modifier-only shortcut ----

    #[test]
    fn modifier_only_hold_only() {
        let mut m = fn_machine(HotkeyMode::HoldOnly);
        let d = m.on_event(fn_down(), 0);
        assert_eq!(d.action, Some(Action::Start));
        assert!(!d.swallow);
        let d = m.on_event(fn_up(), 2000);
        assert_eq!(d.action, Some(Action::Stop));
        assert!(!d.swallow);
    }

    #[test]
    fn modifier_only_hold_or_tap() {
        let mut m = fn_machine(HotkeyMode::HoldOrTap);
        assert_eq!(act(&mut m, fn_down(), 0), Some(Action::Start));
        assert_eq!(act(&mut m, fn_up(), 100), None);
        assert_eq!(act(&mut m, fn_down(), 3000), Some(Action::Stop));
        assert_eq!(act(&mut m, fn_up(), 3050), None);
        assert_eq!(act(&mut m, fn_down(), 4000), Some(Action::Start));
        assert_eq!(act(&mut m, fn_up(), 4400), Some(Action::Stop));
    }

    #[test]
    fn modifier_only_toggle() {
        let mut m = fn_machine(HotkeyMode::Toggle);
        assert_eq!(act(&mut m, fn_down(), 0), Some(Action::Start));
        assert_eq!(act(&mut m, fn_up(), 900), None);
        assert_eq!(act(&mut m, fn_down(), 2000), Some(Action::Stop));
        assert_eq!(act(&mut m, fn_up(), 2100), None);
    }

    #[test]
    fn modifier_only_duplicate_flag_events_are_ignored() {
        let mut m = fn_machine(HotkeyMode::HoldOnly);
        assert_eq!(act(&mut m, fn_down(), 0), Some(Action::Start));
        assert_eq!(act(&mut m, fn_down(), 10), None);
        assert_eq!(act(&mut m, fn_up(), 20), Some(Action::Stop));
        assert_eq!(act(&mut m, fn_up(), 30), None);
    }

    #[test]
    fn modifier_only_other_modifier_events_are_ignored() {
        let mut m = fn_machine(HotkeyMode::HoldOnly);
        let shift = ev(
            KeyKind::FlagsChanged,
            56,
            KeyModifiers {
                shift: true,
                ..KeyModifiers::default()
            },
            false,
        );
        assert_eq!(m.on_event(shift, 0), Decision::default());
    }

    #[test]
    fn modifier_only_right_option() {
        let mut m = HotkeyMachine::new(
            Hotkey {
                key_code: 61,
                modifiers: Modifiers::default(),
            },
            HotkeyMode::HoldOnly,
        );
        assert_eq!(
            act(&mut m, ev(KeyKind::FlagsChanged, 61, opt(), false), 0),
            Some(Action::Start)
        );
        assert_eq!(
            act(
                &mut m,
                ev(KeyKind::FlagsChanged, 61, KeyModifiers::default(), false),
                500
            ),
            Some(Action::Stop)
        );
    }

    #[test]
    fn modifier_only_other_key_quickly_cancels_and_release_is_silent() {
        let mut m = fn_machine(HotkeyMode::HoldOnly);
        act(&mut m, fn_down(), 0);
        let fn_mods = KeyModifiers {
            function: true,
            ..KeyModifiers::default()
        };
        let d = m.on_event(down(122, fn_mods), 80); // fn+F1
        assert_eq!(d.action, Some(Action::Cancel));
        assert!(!d.swallow);
        assert_eq!(act(&mut m, fn_up(), 200), None);
        assert!(!m.is_recording());
    }

    #[test]
    fn modifier_only_other_key_late_keeps_what_was_said_and_never_latches() {
        for mode in [HotkeyMode::HoldOnly, HotkeyMode::HoldOrTap] {
            let mut m = fn_machine(mode);
            act(&mut m, fn_down(), 0);
            let d = m.on_event(down(0, KeyModifiers::default()), 2000);
            assert_eq!(d.action, Some(Action::Stop), "{mode:?}");
            assert!(!d.swallow);
            assert_eq!(act(&mut m, fn_up(), 2500), None);
            assert!(!m.is_recording());
        }
    }

    fn right_option(mode: HotkeyMode) -> HotkeyMachine {
        HotkeyMachine::new(
            Hotkey {
                key_code: 61,
                modifiers: Modifiers::default(),
            },
            mode,
        )
    }
    fn ropt_down() -> KeyEvent {
        ev(KeyKind::FlagsChanged, 61, opt(), false)
    }
    fn ropt_up() -> KeyEvent {
        ev(KeyKind::FlagsChanged, 61, KeyModifiers::default(), false)
    }

    #[test]
    fn typing_a_character_with_right_option_never_leaves_a_dictation_running() {
        // ⌥ held a moment, then a key (e.g. "{" on a French keyboard).
        for (gap, expected) in [
            (100, Action::Cancel),
            (900, Action::Cancel),
            (2000, Action::Stop),
        ] {
            let mut m = right_option(HotkeyMode::HoldOnly);
            assert_eq!(act(&mut m, ropt_down(), 0), Some(Action::Start));
            let d = m.on_event(down(23, opt()), gap);
            assert_eq!(d.action, Some(expected), "after {gap} ms");
            assert!(!d.swallow, "the character must be typed");
            assert_eq!(act(&mut m, ropt_up(), gap + 50), None);
            assert!(!m.is_recording());
            // A combination is not the first tap of a double tap.
            assert_eq!(act(&mut m, ropt_down(), gap + 200), Some(Action::Start));
            assert_eq!(act(&mut m, ropt_up(), gap + 900), Some(Action::Stop));
        }
    }

    #[test]
    fn double_tap_starts_a_continuous_dictation_that_the_next_press_stops() {
        let mut m = right_option(HotkeyMode::HoldOnly);
        // First tap: started then dropped as too short.
        assert_eq!(act(&mut m, ropt_down(), 0), Some(Action::Start));
        assert_eq!(act(&mut m, ropt_up(), 120), Some(Action::Stop));
        // Second press soon after: continuous, its release does nothing.
        assert_eq!(act(&mut m, ropt_down(), 350), Some(Action::Start));
        assert_eq!(act(&mut m, ropt_up(), 450), None);
        assert!(m.is_recording());
        // Talking for a while, then one press stops, and its release does nothing.
        assert_eq!(act(&mut m, ropt_down(), 30_000), Some(Action::Stop));
        assert_eq!(act(&mut m, ropt_up(), 30_100), None);
        assert!(!m.is_recording());
        // The next hold is a normal hold again.
        assert_eq!(act(&mut m, ropt_down(), 31_000), Some(Action::Start));
        assert_eq!(act(&mut m, ropt_up(), 33_000), Some(Action::Stop));
    }

    #[test]
    fn double_tap_needs_two_short_taps_close_together() {
        // Too slow between the taps: two separate short taps.
        let mut m = right_option(HotkeyMode::HoldOnly);
        act(&mut m, ropt_down(), 0);
        act(&mut m, ropt_up(), 100);
        assert_eq!(
            act(&mut m, ropt_down(), 100 + DOUBLE_TAP_MS + 1),
            Some(Action::Start)
        );
        assert_eq!(act(&mut m, ropt_up(), 700), Some(Action::Stop));
        // A real hold followed by a quick press: no continuous dictation.
        let mut m = right_option(HotkeyMode::HoldOnly);
        act(&mut m, ropt_down(), 0);
        assert_eq!(act(&mut m, ropt_up(), 2000), Some(Action::Stop));
        assert_eq!(act(&mut m, ropt_down(), 2100), Some(Action::Start));
        assert_eq!(act(&mut m, ropt_up(), 2150), Some(Action::Stop));
        // Escape ends a continuous dictation, and forgets it.
        let mut m = right_option(HotkeyMode::HoldOnly);
        act(&mut m, ropt_down(), 0);
        act(&mut m, ropt_up(), 100);
        act(&mut m, ropt_down(), 300);
        act(&mut m, ropt_up(), 400);
        assert_eq!(
            act(&mut m, down(53, KeyModifiers::default()), 5000),
            Some(Action::Cancel)
        );
        assert_eq!(act(&mut m, ropt_down(), 6000), Some(Action::Start));
        assert_eq!(act(&mut m, ropt_up(), 8000), Some(Action::Stop));
    }

    #[test]
    fn double_tap_works_with_a_key_combination_too() {
        let mut m = HotkeyMachine::new(
            Hotkey {
                key_code: SPACE,
                modifiers: Modifiers {
                    control: true,
                    option: true,
                    ..Modifiers::default()
                },
            },
            HotkeyMode::HoldOnly,
        );
        let mods = KeyModifiers {
            control: true,
            option: true,
            ..KeyModifiers::default()
        };
        act(&mut m, down(SPACE, mods), 0);
        act(&mut m, up(SPACE, mods), 100);
        assert_eq!(act(&mut m, down(SPACE, mods), 300), Some(Action::Start));
        assert_eq!(act(&mut m, up(SPACE, mods), 380), None);
        assert_eq!(act(&mut m, down(SPACE, mods), 9000), Some(Action::Stop));
    }

    #[test]
    fn modifier_only_other_key_while_idle_is_nothing() {
        let mut m = fn_machine(HotkeyMode::HoldOnly);
        assert_eq!(
            m.on_event(down(0, KeyModifiers::default()), 0),
            Decision::default()
        );
        assert_eq!(act(&mut m, fn_down(), 10), Some(Action::Start));
    }

    #[test]
    fn modifier_only_toggle_stop_press_then_other_key_no_action() {
        let mut m = fn_machine(HotkeyMode::Toggle);
        act(&mut m, fn_down(), 0);
        act(&mut m, fn_up(), 50);
        assert_eq!(act(&mut m, fn_down(), 1000), Some(Action::Stop));
        assert_eq!(act(&mut m, down(0, KeyModifiers::default()), 1010), None);
    }

    #[test]
    fn modifier_only_escape() {
        let mut m = fn_machine(HotkeyMode::HoldOrTap);
        act(&mut m, fn_down(), 0);
        act(&mut m, fn_up(), 100);
        let d = m.on_event(down(ESCAPE, KeyModifiers::default()), 900);
        assert_eq!(
            d,
            Decision {
                swallow: true,
                action: Some(Action::Cancel)
            }
        );
        assert_eq!(act(&mut m, fn_down(), 2000), Some(Action::Start));
    }
}
