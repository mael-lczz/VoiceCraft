//! Menu-bar item: open the app, dictate, start or open a meeting, pause or resume it, the last
//! dictations (a click copies one), quit.
//! There is deliberately no "stop meeting" entry: only the meeting view's Stop button stops.

use cv_domain::app::{Command, DictationPhase, FocusTarget};
use cv_platform_macos::shell::{self, MenuEntry};

use super::{Services, now_ms};

const OPEN: isize = 1;
const DICTATE: isize = 2;
const MEETING: isize = 3;
const PAUSE: isize = 4;
const QUIT: isize = 9;
/// Tags of the recent dictations: `RECENT + index`.
const RECENT: isize = 100;
const RECENT_COUNT: usize = 5;
const RECENT_CHARS: usize = 48;

/// One line of a dictation for the menu.
fn menu_line(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= RECENT_CHARS {
        flat
    } else {
        let cut: String = flat.chars().take(RECENT_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    }
}

fn recent_texts(sv: &Services) -> Vec<String> {
    sv.storage
        .list_history(None, RECENT_COUNT * 2, 0)
        .unwrap_or_default()
        .into_iter()
        .map(|e| e.text)
        .filter(|t| !t.trim().is_empty())
        .take(RECENT_COUNT)
        .collect()
}

fn entries(sv: &Services) -> Vec<MenuEntry> {
    let s = sv.state.get();
    let dictating = !matches!(s.dictation, DictationPhase::Idle);
    let mut entries = vec![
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
    ];
    if let Some(m) = &s.meeting {
        entries.push(MenuEntry {
            tag: PAUSE,
            title: sv.t(if m.is_paused() {
                "menu-resume-meeting"
            } else {
                "menu-pause-meeting"
            }),
            enabled: true,
        });
    }
    entries.push(MenuEntry::separator());
    let recent = recent_texts(sv);
    if !recent.is_empty() {
        entries.push(MenuEntry {
            tag: 0,
            title: sv.t("menu-recent"),
            enabled: false,
        });
        for (index, text) in recent.iter().enumerate() {
            entries.push(MenuEntry {
                tag: RECENT + index as isize,
                title: menu_line(text),
                enabled: true,
            });
        }
        entries.push(MenuEntry::separator());
    }
    entries.push(MenuEntry {
        tag: QUIT,
        title: sv.t("menu-quit"),
        enabled: true,
    });
    entries
}

/// Creates the menu-bar item.
pub fn install(sv: &Services) {
    let handler_sv = sv.clone();
    shell::menubar_install(sv.t("app-name"), entries(sv), move |tag| {
        select(&handler_sv, tag)
    });
    // ⌘Q goes through the same "Quit" as this menu (it asks first while a meeting records).
    // The app menu appears once the window library runs: looked for a few times.
    let _ = std::thread::Builder::new()
        .name("cv-quit-menu".into())
        .spawn(|| {
            for _ in 0..10 {
                let (tx, rx) = crossbeam_channel::bounded(1);
                shell::on_main_later(move |mtm| {
                    let _ = tx.send(shell::route_quit_item(mtm, QUIT));
                });
                if rx.recv().unwrap_or(false) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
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
        PAUSE => {
            if let Some(m) = sv.state.get().meeting {
                let _ = sv.commands.send(Command::SetMeetingPaused(!m.is_paused()));
            }
        }
        QUIT => {
            let _ = sv.commands.send(Command::Quit);
        }
        tag if tag >= RECENT => {
            let index = usize::try_from(tag - RECENT).unwrap_or(usize::MAX);
            if let Some(text) = recent_texts(sv).get(index) {
                cv_platform_macos::paste::set_pasteboard_text(text);
                sv.set_state(|s| {
                    s.notice = Some((
                        cv_domain::app::DictationNotice::CopiedOnly(
                            cv_domain::app::CopyReason::Setting,
                        ),
                        now_ms(),
                    ))
                });
            }
        }
        _ => {}
    }
    refresh(sv);
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_dictations_are_shortened_for_the_menu() {
        assert_eq!(super::menu_line("  Bonjour\n Anna "), "Bonjour Anna");
        let long = "mot ".repeat(30);
        let line = super::menu_line(&long);
        assert!(line.ends_with('…') && line.chars().count() <= 48);
    }
}
