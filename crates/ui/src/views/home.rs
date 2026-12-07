//! Home: greeting, hero card with the shortcut, weekly stats and recent dictations.

use cv_domain::app::{Command, ModelState, Permission, PrivacyPaneId};
use cv_storage::HistoryEntry;
use egui::{Align, Frame, Layout, Margin, RichText, ScrollArea, Ui};

use super::{model_status_text, model_tag, permission_text};
use crate::app::CraftApp;
use crate::format::{format_local, hotkey_keys};
use crate::theme::{self, CONTROL_HEIGHT, Tokens, radius, size, space};
use crate::widgets::{self, SHORTCUT_MARK};

const RECENT_COUNT: usize = 5;
/// Upper bound of the meetings read to count them.
const WEEK_MS: i64 = 7 * 24 * 3_600_000;
/// Typing speed the minutes saved are computed against.
const TYPING_WPM: f64 = 40.0;
/// Shown instead of a number when the week has no dictation.
const NO_DATA: &str = "—";

/// What was dictated during the last seven days.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeekStats {
    pub dictations: usize,
    pub words: usize,
    pub speaking_ms: u64,
}

/// Number of words in a text (runs of non-blank characters).
pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Sums the entries created during the 7 days before `now_ms`.
pub fn week_stats(entries: &[HistoryEntry], now_ms: i64) -> WeekStats {
    let since = now_ms.saturating_sub(WEEK_MS);
    let mut stats = WeekStats::default();
    for entry in entries.iter().filter(|e| e.created_at_ms >= since) {
        stats.dictations += 1;
        stats.words += count_words(&entry.text);
        stats.speaking_ms += u64::try_from(entry.duration_ms).unwrap_or(0);
    }
    stats
}

/// Words dictated across the whole history.
pub fn total_words(entries: &[HistoryEntry]) -> usize {
    entries.iter().map(|e| count_words(&e.text)).sum()
}

/// Minutes saved against typing at 40 words per minute, never negative, rounded.
pub fn minutes_saved(words: usize, speaking_ms: u64) -> u64 {
    let typing = words as f64 / TYPING_WPM;
    let speaking = speaking_ms as f64 / 60_000.0;
    (typing - speaking).max(0.0).round() as u64
}

impl WeekStats {
    /// Texts of the three tiles: words, dictations, minutes saved ("—" without data).
    pub fn tiles(&self) -> [String; 3] {
        if self.dictations == 0 {
            return [NO_DATA.to_owned(), NO_DATA.to_owned(), NO_DATA.to_owned()];
        }
        [
            self.words.to_string(),
            self.dictations.to_string(),
            minutes_saved(self.words, self.speaking_ms).to_string(),
        ]
    }
}

#[derive(Default)]
pub struct HomeView {
    recent: Vec<HistoryEntry>,
    stats: WeekStats,
    total_words: usize,
    meetings: usize,
    loaded_version: Option<u64>,
    /// What the data looked like at the last reload (see `Storage::history_fingerprint`):
    /// during a meeting the data changes with every line, the dictations do not.
    loaded_data: Option<DataKey>,
}

type DataKey = ((i64, i64, i64), (i64, i64, i64));

fn data_key(app: &CraftApp) -> Option<DataKey> {
    let storage = &app.shared.storage;
    Some((
        storage.history_fingerprint().ok()?,
        storage.meetings_fingerprint().ok()?,
    ))
}

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.home);
    view.ui(ui, app);
    app.home = view;
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl HomeView {
    fn reload(&mut self, app: &mut CraftApp) {
        let now = now_ms();
        let mut entries = match app.shared.storage.list_all_history() {
            Ok(rows) => rows,
            Err(_) => {
                app.notice = Some(app.t("common-error-generic"));
                Vec::new()
            }
        };
        self.meetings = match app.shared.storage.meetings_fingerprint() {
            Ok((count, ..)) => usize::try_from(count).unwrap_or(0),
            Err(_) => 0,
        };
        self.stats = week_stats(&entries, now);
        self.total_words = total_words(&entries);
        entries.reverse();
        entries.truncate(RECENT_COUNT);
        self.recent = entries;
        self.loaded_version = Some(app.state.data_version);
    }

    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        if self.loaded_version != Some(app.state.data_version) {
            let key = data_key(app);
            if key.is_none() || key != self.loaded_data {
                self.reload(app);
                self.loaded_data = key;
            }
            self.loaded_version = Some(app.state.data_version);
        }
        widgets::page_title(ui, &t, &app.t("title-home"));
        ScrollArea::vertical()
            .id_salt("home-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(space::S);
                permission_banner(ui, app, &t);
                hero_card(ui, app, &t);
                ui.add_space(space::L);
                stat_tiles(ui, app, &t, &self.stats);
                totals_line(ui, app, &t, self.total_words, self.meetings);
                widgets::section_header(ui, &t, &app.t("home-recent"));
                if self.recent.is_empty() {
                    widgets::empty_state(ui, &t, &app.t("home-recent-empty"), None);
                }
                for entry in &self.recent {
                    recent_row(ui, app, &t, entry);
                }
                ui.add_space(space::L);
            });
    }
}

fn row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_wrapped(|ui| {
        ui.set_min_height(CONTROL_HEIGHT);
        add(ui)
    })
    .inner
}

/// The big lilac card: the sentence with the shortcut, a line of reassurance and the model state.
fn hero_card(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let model = app.state.model.clone();
    let keys = hotkey_keys(&app.i18n, &app.settings.dictation.hotkey);
    let line = app.t_args("home-hero", &[("shortcut", SHORTCUT_MARK.into())]);
    Frame::new()
        .fill(t.lilac)
        .stroke(t.hairline())
        .corner_radius(radius::HERO)
        .inner_margin(Margin::same(space::L as i8 + 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::hero_line(ui, t, &line, &keys);
            ui.add_space(space::S);
            ui.add(egui::Label::new(RichText::new(app.t("home-hero-sub")).color(t.ink)).wrap());
            ui.add_space(space::M);
            let action = match &model {
                ModelState::Missing => {
                    Some((app.t("model-download"), Command::StartModelDownload, true))
                }
                ModelState::Failed(_) => {
                    Some((app.t("common-retry"), Command::StartModelDownload, true))
                }
                ModelState::Downloading { .. } => {
                    Some((app.t("common-cancel"), Command::CancelModelDownload, false))
                }
                _ => None,
            };
            row(ui, |ui| {
                let (key, kind) = model_tag(&model);
                widgets::tag(ui, t, &app.t(key), kind);
                ui.add(
                    egui::Label::new(
                        RichText::new(model_status_text(app, &model))
                            .size(size::SMALL)
                            .color(t.ink),
                    )
                    .wrap(),
                );
                if let Some((label, command, primary)) = action {
                    let button = if primary {
                        widgets::primary_button(t, &label)
                    } else {
                        widgets::secondary_button(t, &label)
                    };
                    if ui.add(button.small()).clicked() {
                        app.send(command);
                    }
                }
            });
        });
}

/// Permission problems as a sun-coloured banner with the fix buttons.
fn permission_banner(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    let mic = app.state.mic_permission;
    let accessibility = app.state.accessibility_permission;
    if mic == Permission::Granted && accessibility == Permission::Granted {
        return;
    }
    widgets::card_filled(ui, t, t.sun, |ui| {
        if mic != Permission::Granted {
            permission_problem(
                ui,
                app,
                t,
                &app.t("home-mic-problem"),
                mic,
                Command::RequestMicrophone,
                PrivacyPaneId::Microphone,
            );
        }
        if accessibility != Permission::Granted {
            if mic != Permission::Granted {
                ui.add_space(space::M);
            }
            permission_problem(
                ui,
                app,
                t,
                &app.t("home-accessibility-problem"),
                accessibility,
                Command::RequestAccessibility,
                PrivacyPaneId::Accessibility,
            );
            if accessibility == Permission::Denied {
                crate::views::accessibility_denied_help(ui, app, t);
            }
        }
    });
    ui.add_space(space::L);
}

/// A permission problem with its fix button (request first, System Settings once denied).
fn permission_problem(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    text: &str,
    permission: Permission,
    request: Command,
    pane: PrivacyPaneId,
) {
    ui.add(egui::Label::new(RichText::new(text).family(theme::semibold()).color(t.ink)).wrap());
    ui.label(
        RichText::new(permission_text(app, permission))
            .size(size::SMALL)
            .color(t.ink),
    );
    ui.add_space(space::XS);
    ui.horizontal_wrapped(|ui| {
        if permission == Permission::Denied {
            if ui
                .add(widgets::secondary_button(t, &app.t("permission-open-settings")).small())
                .clicked()
            {
                app.send(Command::OpenPrivacyPane(pane));
            }
        } else if ui
            .add(widgets::primary_button(t, &app.t("permission-allow")).small())
            .clicked()
        {
            app.send(request);
        }
    });
}

/// Three pastel tiles: words, dictations and minutes saved over the last seven days.
fn stat_tiles(ui: &mut Ui, app: &CraftApp, t: &Tokens, stats: &WeekStats) {
    ui.label(widgets::muted(t, app.t("home-week")));
    ui.add_space(space::XS);
    let values = stats.tiles();
    let tiles = [
        (t.pink, values[0].as_str(), app.t("home-stat-words")),
        (t.sun, values[1].as_str(), app.t("home-stat-dictations")),
        (t.mint, values[2].as_str(), app.t("home-stat-saved")),
    ];
    ui.columns(tiles.len(), |columns| {
        for (column, (fill, value, label)) in columns.iter_mut().zip(tiles) {
            Frame::new()
                .fill(fill)
                .stroke(t.hairline())
                .corner_radius(radius::CARD)
                .inner_margin(Margin::same(space::L as i8 + 2))
                .show(column, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(86.0);
                    ui.add(egui::Label::new(
                        RichText::new(value)
                            .font(egui::FontId::new(size::STAT, theme::serif()))
                            .color(t.ink),
                    ));
                    ui.add(
                        egui::Label::new(
                            RichText::new(label)
                                .size(size::SMALL)
                                .family(theme::semibold())
                                .color(t.ink),
                        )
                        .wrap(),
                    );
                });
        }
    });
}

/// A light line under the tiles: all-time words dictated and meetings.
fn totals_line(ui: &mut Ui, app: &CraftApp, t: &Tokens, words: usize, meetings: usize) {
    ui.add_space(space::S);
    let text = app.t_args(
        "home-totals",
        &[
            ("words", crate::format::num(words as u64)),
            ("meetings", crate::format::num(meetings as u64)),
        ],
    );
    ui.add(egui::Label::new(widgets::small_muted(t, text)).wrap());
}

fn recent_row(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, entry: &HistoryEntry) {
    ui.push_id(entry.id.0, |ui| {
        widgets::card(ui, t, |ui| {
            row(ui, |ui| {
                ui.label(widgets::small_muted(
                    t,
                    format_local(entry.created_at_ms, &app.t("datetime-format")),
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if app.is_copied(ui.ctx(), entry.id.0) {
                        app.t("common-copied")
                    } else {
                        app.t("common-copy")
                    };
                    if ui
                        .add(
                            widgets::secondary_button(t, &label)
                                .small()
                                .icon(crate::icons::Icon::Copy),
                        )
                        .clicked()
                    {
                        app.copy_text(ui.ctx(), entry.id.0, &entry.text);
                    }
                });
            });
            ui.add(egui::Label::new(widgets::two_lines(&entry.text, t.ink)).selectable(false));
        });
    });
    ui.add_space(space::S);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::HistoryId;

    fn entry(created_at_ms: i64, text: &str, duration_ms: i64) -> HistoryEntry {
        HistoryEntry {
            id: HistoryId(1),
            created_at_ms,
            text: text.to_owned(),
            raw_text: text.to_owned(),
            engine: "parakeet".to_owned(),
            language: None,
            duration_ms,
            target_app: None,
            pasted: true,
            audio_path: None,
        }
    }

    #[test]
    fn words_are_counted_across_whitespace() {
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("  bonjour   le\nmonde "), 3);
    }

    #[test]
    fn minutes_saved_rounds_and_never_goes_negative() {
        // 400 words = 10 min of typing, 2 min of speaking.
        assert_eq!(minutes_saved(400, 120_000), 8);
        // 20 words = 0.5 min of typing, 10 s of speaking: 0.33, rounds to 0.
        assert_eq!(minutes_saved(20, 10_000), 0);
        // Speaking longer than typing would take.
        assert_eq!(minutes_saved(10, 600_000), 0);
        assert_eq!(minutes_saved(0, 0), 0);
        // 100 words = 2.5 min of typing, 1 min of speaking: 1.5 rounds to 2.
        assert_eq!(minutes_saved(100, 60_000), 2);
    }

    #[test]
    fn week_stats_only_counts_the_last_seven_days() {
        let now = 1_800_000_000_000;
        let entries = [
            entry(now - 1_000, "un deux trois", 3_000),
            entry(now - WEEK_MS + 1, "quatre cinq", 2_000),
            entry(now - WEEK_MS - 1, "trop vieux pour compter", 9_000),
        ];
        let stats = week_stats(&entries, now);
        assert_eq!(
            stats,
            WeekStats {
                dictations: 2,
                words: 5,
                speaking_ms: 5_000
            }
        );
    }

    #[test]
    fn total_words_sums_every_entry() {
        let entries = [entry(1, "un deux", 0), entry(2, "trois", 0)];
        assert_eq!(total_words(&entries), 3);
        assert_eq!(total_words(&[]), 0);
    }

    #[test]
    fn negative_durations_count_as_zero() {
        let stats = week_stats(&[entry(10, "a b", -5)], 20);
        assert_eq!(stats.speaking_ms, 0);
        assert_eq!(stats.words, 2);
    }

    #[test]
    fn tiles_show_a_dash_without_data() {
        assert_eq!(WeekStats::default().tiles(), ["—", "—", "—"]);
        let stats = WeekStats {
            dictations: 2,
            words: 400,
            speaking_ms: 120_000,
        };
        assert_eq!(stats.tiles(), ["400", "2", "8"]);
    }
}
