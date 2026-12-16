//! Pure text formatting helpers (shortcuts, sizes, timestamps).

use chrono::{DateTime, Local, TimeZone};
use cv_domain::settings::Hotkey;
use cv_i18n::I18n;
use cv_storage::Segment;
use std::collections::HashMap;

/// A modifier key pressed alone: its symbol and whether it is the right-hand one.
fn modifier_key(code: u16) -> Option<(&'static str, bool)> {
    Some(match code {
        55 => ("⌘", false),
        54 => ("⌘", true),
        56 => ("⇧", false),
        60 => ("⇧", true),
        58 => ("⌥", false),
        61 => ("⌥", true),
        59 => ("⌃", false),
        62 => ("⌃", true),
        63 => ("fn", false),
        _ => return None,
    })
}

/// Key codes of F1 to F20 (index 0 is F1).
const FUNCTION_KEYS: [u16; 20] = [
    122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
];

/// Name of a key that has no printable label, or `None`.
fn named_key(i18n: &I18n, code: u16) -> Option<String> {
    if let Some(index) = FUNCTION_KEYS.iter().position(|c| *c == code) {
        return Some(format!("F{}", index + 1));
    }
    let key = match code {
        49 => "key-space",
        36 => "key-return",
        48 => "key-tab",
        51 => "key-delete",
        117 => "key-forward-delete",
        53 => "key-escape",
        115 => "key-home",
        119 => "key-end",
        116 => "key-page-up",
        121 => "key-page-down",
        76 => "key-keypad-enter",
        123 => return Some("←".to_owned()),
        124 => return Some("→".to_owned()),
        125 => return Some("↓".to_owned()),
        126 => return Some("↑".to_owned()),
        _ => return None,
    };
    Some(i18n.t(key))
}

/// Keycaps of a shortcut. `label` gives the printable label of a key code in the current keyboard
/// layout (injected so that tests do not depend on the keyboard).
fn keys_with(i18n: &I18n, hotkey: &Hotkey, label: impl Fn(u16) -> Option<String>) -> Vec<String> {
    let own = modifier_key(hotkey.key_code);
    let m = &hotkey.modifiers;
    let mut parts: Vec<String> = Vec::new();
    for (on, symbol) in [
        (m.control, "⌃"),
        (m.option, "⌥"),
        (m.shift, "⇧"),
        (m.command, "⌘"),
        (m.function, "fn"),
    ] {
        // A modifier-only shortcut is shown once, even if its own flag is set.
        if on && own.is_none_or(|(s, _)| s != symbol) {
            parts.push(symbol.to_owned());
        }
    }
    if let Some((symbol, right)) = own {
        parts.push(symbol.to_owned());
        if right {
            parts.push(i18n.t("key-side-right"));
        }
    } else {
        parts.push(
            named_key(i18n, hotkey.key_code)
                .or_else(|| label(hotkey.key_code))
                .unwrap_or_else(|| {
                    i18n.t_args(
                        "key-unknown",
                        &[("code", cv_i18n::Arg::from(i64::from(hotkey.key_code)))],
                    )
                }),
        );
    }
    parts
}

/// The keys of a shortcut, one entry per keycap, for example ["⌥", "Space"] ("Espace" in French).
pub fn hotkey_keys(i18n: &I18n, hotkey: &Hotkey) -> Vec<String> {
    keys_with(i18n, hotkey, cv_platform_macos::paste::key_label)
}

/// Text keys of a meeting alert: (short text for the pill, sentence for the main window), and
/// the `count` argument both take.
pub fn meeting_alert_keys(
    alert: cv_domain::app::MeetingAlert,
) -> (&'static str, &'static str, Option<u32>) {
    use cv_domain::app::MeetingAlert as A;
    match alert {
        A::ModelNotReady => (
            "pill-alert-model-not-ready",
            "meeting-alert-model-not-ready",
            None,
        ),
        A::MicLost => ("pill-alert-mic-lost", "meeting-alert-mic-lost", None),
        A::MicBack => ("pill-alert-mic-back", "meeting-alert-mic-back", None),
        A::AudioNotSaved => (
            "pill-alert-audio-not-saved",
            "meeting-alert-audio-not-saved",
            None,
        ),
        A::PartsMissed(n) => (
            "pill-alert-parts-missed",
            "meeting-alert-parts-missed",
            Some(n),
        ),
        A::SummaryFailed => (
            "pill-alert-summary-failed",
            "meeting-alert-summary-failed",
            None,
        ),
        A::Marked => ("pill-alert-marked", "meeting-alert-marked", None),
    }
}

/// Formats a shortcut the way macOS shows it, for example "⌥ Space" ("⌥ Espace" in French).
pub fn format_hotkey(i18n: &I18n, hotkey: &Hotkey) -> String {
    hotkey_keys(i18n, hotkey).join(" ")
}

/// Fluent numeric argument from an unsigned count.
pub fn num(n: u64) -> cv_i18n::Arg {
    cv_i18n::Arg::from(i64::try_from(n).unwrap_or(i64::MAX))
}

/// Whole megabytes (rounded down) of a byte count.
pub fn megabytes(bytes: u64) -> u64 {
    bytes / 1_000_000
}

/// Download progress in 0..=1 (0 when the total is unknown).
pub fn progress_fraction(downloaded: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    (downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32
}

/// Formats a Unix timestamp in milliseconds with a strftime pattern in the given zone.
pub fn format_ms<Tz: TimeZone>(ms: i64, tz: &Tz, pattern: &str) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match DateTime::from_timestamp_millis(ms) {
        Some(utc) => utc.with_timezone(tz).format(pattern).to_string(),
        None => String::new(),
    }
}

/// Same as [`format_ms`] in the local time zone.
pub fn format_local(ms: i64, pattern: &str) -> String {
    format_ms(ms, &Local, pattern)
}

/// Label of speaker `n` (0-based): the name the user gave, else `person(n + 1)`
/// ("Person 3").
pub fn speaker_label(
    n: u32,
    names: &HashMap<u32, String>,
    person: impl FnOnce(u32) -> String,
) -> String {
    match names.get(&n).map(|s| s.trim()) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => person(n + 1),
    }
}

/// Labels of the speakers `0..=max` found in `segments` (index = speaker).
pub fn speaker_labels(
    segments: &[Segment],
    names: &HashMap<u32, String>,
    person: impl Fn(u32) -> String,
) -> Vec<String> {
    let count = segments
        .iter()
        .filter_map(|s| s.speaker)
        .max()
        .map_or(0, |m| m + 1);
    (0..count)
        .map(|n| speaker_label(n, names, &person))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::settings::Modifiers;

    fn en() -> I18n {
        I18n::new(cv_i18n::Lang::En).expect("en bundle")
    }

    fn hk(key_code: u16, mods: Modifiers) -> Hotkey {
        Hotkey {
            key_code,
            modifiers: mods,
        }
    }

    fn fake_label(code: u16) -> Option<String> {
        match code {
            0 => Some("Q".to_owned()),
            40 => Some("K".to_owned()),
            _ => None,
        }
    }

    fn keys(i18n: &I18n, hotkey: &Hotkey) -> Vec<String> {
        keys_with(i18n, hotkey, fake_label)
    }

    fn fr() -> I18n {
        I18n::new(cv_i18n::Lang::Fr).expect("fr bundle")
    }

    #[test]
    fn default_hotkey_is_the_right_option_key() {
        assert_eq!(keys(&en(), &Hotkey::default()), ["⌥", "right"]);
        assert_eq!(keys(&fr(), &Hotkey::default()), ["⌥", "droite"]);
    }

    #[test]
    fn modifiers_use_macos_order() {
        let all = Modifiers {
            option: true,
            command: true,
            control: true,
            shift: true,
            function: true,
        };
        assert_eq!(keys(&en(), &hk(40, all)), ["⌃", "⌥", "⇧", "⌘", "fn", "K"]);
    }

    #[test]
    fn named_keys_are_translated() {
        let none = Modifiers::default();
        assert_eq!(keys(&en(), &hk(122, none)), ["F1"]);
        assert_eq!(keys(&en(), &hk(90, none)), ["F20"]);
        assert_eq!(keys(&en(), &hk(99, none)), ["F3"]);
        assert_eq!(keys(&en(), &hk(126, none)), ["↑"]);
        assert_eq!(keys(&en(), &hk(53, none)), ["Esc"]);
        assert_eq!(keys(&fr(), &hk(53, none)), ["Échap"]);
        assert_eq!(keys(&fr(), &hk(36, none)), ["Retour"]);
        assert_eq!(keys(&en(), &hk(76, none)), ["Enter"]);
        assert_eq!(keys(&en(), &hk(121, none)), ["Page down"]);
    }

    #[test]
    fn modifier_only_shortcuts_show_the_side() {
        let none = Modifiers::default();
        assert_eq!(keys(&en(), &hk(61, none)), ["⌥", "right"]);
        assert_eq!(keys(&fr(), &hk(61, none)), ["⌥", "droite"]);
        assert_eq!(keys(&en(), &hk(58, none)), ["⌥"]);
        assert_eq!(keys(&en(), &hk(54, none)), ["⌘", "right"]);
        assert_eq!(keys(&en(), &hk(63, none)), ["fn"]);
        // The own flag of the key is not repeated.
        let option = Modifiers {
            option: true,
            ..none
        };
        assert_eq!(keys(&en(), &hk(61, option)), ["⌥", "right"]);
        let with_shift = Modifiers {
            shift: true,
            ..none
        };
        assert_eq!(keys(&en(), &hk(62, with_shift)), ["⇧", "⌃", "right"]);
    }

    #[test]
    fn layout_labels_and_fallback() {
        let none = Modifiers::default();
        assert_eq!(keys(&en(), &hk(0, none)), ["Q"]);
        assert_eq!(keys(&en(), &hk(999, none)), ["Key 999"]);
        assert_eq!(keys(&fr(), &hk(999, none)), ["Touche 999"]);
    }

    #[test]
    fn text_is_the_keys_joined() {
        let option_space = hk(
            49,
            Modifiers {
                option: true,
                ..Modifiers::default()
            },
        );
        assert_eq!(keys(&en(), &option_space).join(" "), "⌥ Space");
    }

    #[test]
    fn sizes_and_progress() {
        assert_eq!(megabytes(632_500_000), 632);
        assert_eq!(progress_fraction(0, 0), 0.0);
        assert_eq!(progress_fraction(50, 100), 0.5);
        assert_eq!(progress_fraction(200, 100), 1.0);
    }

    #[test]
    fn timestamps_format_in_the_given_zone() {
        let utc = chrono::Utc;
        assert_eq!(
            format_ms(1_700_000_000_000, &utc, "%Y-%m-%d %H:%M"),
            "2023-11-14 22:13"
        );
        assert_eq!(format_ms(i64::MAX, &utc, "%H"), "");
    }

    #[test]
    fn speaker_labels_use_names_then_defaults() {
        let mut names = HashMap::new();
        names.insert(1, "  Alice ".to_owned());
        names.insert(2, "   ".to_owned());
        let person = |n: u32| format!("Person {n}");
        assert_eq!(speaker_label(0, &names, person), "Person 1");
        assert_eq!(speaker_label(1, &names, person), "Alice");
        assert_eq!(speaker_label(2, &names, person), "Person 3");
    }
}
