//! Pure text formatting helpers (shortcuts, sizes, timestamps).

use chrono::{DateTime, Local, TimeZone};
use cv_domain::settings::Hotkey;
use cv_i18n::I18n;

/// Virtual key code of the space bar; its name is translated.
const KEY_CODE_SPACE: u16 = 49;

/// Name of a macOS virtual key code (ANSI layout), or `None` when unknown.
fn key_name(code: u16) -> Option<&'static str> {
    Some(match code {
        0 => "A",
        1 => "S",
        2 => "D",
        3 => "F",
        4 => "H",
        5 => "G",
        6 => "Z",
        7 => "X",
        8 => "C",
        9 => "V",
        11 => "B",
        12 => "Q",
        13 => "W",
        14 => "E",
        15 => "R",
        16 => "Y",
        17 => "T",
        18 => "1",
        19 => "2",
        20 => "3",
        21 => "4",
        22 => "6",
        23 => "5",
        24 => "=",
        25 => "9",
        26 => "7",
        27 => "-",
        28 => "8",
        29 => "0",
        30 => "]",
        31 => "O",
        32 => "U",
        33 => "[",
        34 => "I",
        35 => "P",
        36 => "↩",
        37 => "L",
        38 => "J",
        39 => "'",
        40 => "K",
        41 => ";",
        42 => "\\",
        43 => ",",
        44 => "/",
        45 => "N",
        46 => "M",
        47 => ".",
        48 => "⇥",
        50 => "`",
        51 => "⌫",
        53 => "⎋",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        99 => "F3",
        100 => "F8",
        101 => "F9",
        103 => "F11",
        105 => "F13",
        107 => "F14",
        109 => "F10",
        111 => "F12",
        113 => "F15",
        115 => "↖",
        116 => "⇞",
        117 => "⌦",
        118 => "F4",
        119 => "↘",
        120 => "F2",
        121 => "⇟",
        122 => "F1",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        _ => return None,
    })
}

/// The keys of a shortcut, one entry per keycap, for example ["⌥", "Space"] ("Espace" in French).
/// Unknown key codes are shown as "#code".
pub fn hotkey_keys(i18n: &I18n, hotkey: &Hotkey) -> Vec<String> {
    let m = &hotkey.modifiers;
    let mut parts: Vec<String> = Vec::new();
    for (on, symbol) in [
        (m.function, "fn"),
        (m.control, "⌃"),
        (m.option, "⌥"),
        (m.shift, "⇧"),
        (m.command, "⌘"),
    ] {
        if on {
            parts.push(symbol.to_owned());
        }
    }
    parts.push(if hotkey.key_code == KEY_CODE_SPACE {
        i18n.t("key-space")
    } else {
        key_name(hotkey.key_code)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("#{}", hotkey.key_code))
    });
    parts
}

/// Formats a shortcut the way macOS shows it, for example "⌥ Space" ("⌥ Espace" in French) or "fn ⌃ ⇧ ⌘ K".
/// Unknown key codes are shown as "#code".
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

    #[test]
    fn default_hotkey_is_option_space() {
        assert_eq!(format_hotkey(&en(), &Hotkey::default()), "⌥ Space");
        let fr = I18n::new(cv_i18n::Lang::Fr).expect("fr bundle");
        assert_eq!(format_hotkey(&fr, &Hotkey::default()), "⌥ Espace");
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
        assert_eq!(format_hotkey(&en(), &hk(40, all)), "fn ⌃ ⌥ ⇧ ⌘ K");
        let cmd = Modifiers {
            command: true,
            ..Modifiers::default()
        };
        assert_eq!(format_hotkey(&en(), &hk(2, cmd)), "⌘ D");
    }

    #[test]
    fn keys_are_split_for_keycaps() {
        let option_space = hk(
            49,
            Modifiers {
                option: true,
                ..Modifiers::default()
            },
        );
        assert_eq!(hotkey_keys(&en(), &option_space), ["⌥", "Space"]);
        assert_eq!(format_hotkey(&en(), &option_space), "⌥ Space");
    }

    #[test]
    fn special_and_unknown_keys() {
        let none = Modifiers::default();
        assert_eq!(format_hotkey(&en(), &hk(122, none)), "F1");
        assert_eq!(format_hotkey(&en(), &hk(36, none)), "↩");
        assert_eq!(format_hotkey(&en(), &hk(53, none)), "⎋");
        assert_eq!(format_hotkey(&en(), &hk(126, none)), "↑");
        assert_eq!(format_hotkey(&en(), &hk(999, none)), "#999");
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
}
