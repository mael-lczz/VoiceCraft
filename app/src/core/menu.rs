//! Menu-bar item: open the app, dictate, start or open a meeting, quit.
//! There is deliberately no "stop meeting" entry: only the meeting view's Stop button stops.

use cv_domain::app::{Command, DictationPhase, FocusTarget};
use cv_platform_macos::shell::{self, MenuEntry};

use super::{Services, now_ms};

const OPEN: isize = 1;
const DICTATE: isize = 2;
const MEETING: isize = 3;
const QUIT: isize = 9;

fn entries(sv: &Services) -> Vec<MenuEntry> {
    let s = sv.state.get();
    let dictating = !matches!(s.dictation, DictationPhase::Idle);
    vec![
        MenuEntry {
            tag: OPEN,
            title: sv.t("menu-open"),
            enabled: true,
        },
        MenuEntry::separator(),
        MenuEntry {
            tag: DICTATE,
            title: sv.t(if dictating {
                "menu-stop-dictation"
            } else {
                "menu-start-dictation"
            }),
            enabled: true,
        },
        MenuEntry {
            tag: MEETING,
            title: sv.t(if s.meeting.is_some() {
                "menu-open-meeting"
            } else {
                "menu-start-meeting"
            }),
            enabled: true,
        },
        MenuEntry::separator(),
        MenuEntry {
            tag: QUIT,
            title: sv.t("menu-quit"),
            enabled: true,
        },
    ]
}

/// Creates the menu-bar item.
pub fn install(sv: &Services) {
    let handler_sv = sv.clone();
    shell::menubar_install(sv.t("app-name"), entries(sv), move |tag| {
        select(&handler_sv, tag)
    });
}

/// Rebuilds the menu (language change, meeting started or stopped, dictation state).
pub fn refresh(sv: &Services) {
    shell::menubar_update(entries(sv));
}

fn select(sv: &Services, tag: isize) {
    match tag {
        OPEN => {
            sv.set_state(|s| s.focus_request = Some((FocusTarget::Main, now_ms())));
            shell::activate_app();
        }
        DICTATE => {
            let _ = sv.commands.send(Command::ToggleDictation);
        }
        MEETING => match sv.state.get().meeting {
            Some(m) => {
                sv.set_state(|s| {
                    s.focus_request = Some((FocusTarget::MeetingWindow(m.id), now_ms()))
                });
                shell::activate_app();
            }
            None => {
                let _ = sv.commands.send(Command::StartMeeting);
            }
        },
        QUIT => {
            let _ = sv.commands.send(Command::Quit);
        }
        _ => {}
    }
    refresh(sv);
}
