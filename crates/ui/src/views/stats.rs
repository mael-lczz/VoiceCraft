//! Statistics: totals for a period, words per day or month, most used apps and languages.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, TimeZone};
use cv_storage::HistoryEntry;
use egui::{Frame, Margin, RichText, ScrollArea, Sense, Ui, pos2, vec2};

use super::home::{count_words, minutes_saved};
use crate::app::CraftApp;
use crate::format::num;
use crate::theme::{self, Tokens, radius, size, space};
use crate::widgets::{self, TagKind};

const TOP_APPS: usize = 5;
/// Most months drawn for the "all time" chart.
const MAX_MONTHS: usize = 36;
const CHART_HEIGHT: f32 = 180.0;
const AXIS_HEIGHT: f32 = 22.0;
const ALL_MEETINGS: usize = 100_000;
const NO_DATA: &str = "—";
const KNOWN_LANGUAGES: [&str; 7] = ["fr", "en", "de", "es", "it", "nl", "pt"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Period {
    Days7,
    #[default]
    Days30,
    Months12,
    All,
}

impl Period {
    const ALL: [Period; 4] = [Period::Days7, Period::Days30, Period::Months12, Period::All];

    fn key(self) -> &'static str {
        match self {
            Period::Days7 => "stats-period-7d",
            Period::Days30 => "stats-period-30d",
            Period::Months12 => "stats-period-12m",
            Period::All => "stats-period-all",
        }
    }

    fn per_month(self) -> bool {
        matches!(self, Period::Months12 | Period::All)
    }
}

/// One bar of the chart: the first day of the day or month, and the words dictated in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bucket {
    pub start: NaiveDate,
    pub words: usize,
}

/// Everything shown on the page for one period.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub words: usize,
    pub dictations: usize,
    pub speaking_ms: u64,
    pub meetings: usize,
    pub meetings_ms: u64,
    pub buckets: Vec<Bucket>,
    pub apps: Vec<(String, usize)>,
    pub languages: Vec<(String, usize)>,
}

impl Stats {
    pub fn minutes_saved(&self) -> u64 {
        minutes_saved(self.words, self.speaking_ms)
    }

    pub fn wpm(&self) -> Option<u64> {
        words_per_minute(self.words, self.speaking_ms)
    }
}

/// Average speaking speed; `None` without speaking time.
pub fn words_per_minute(words: usize, speaking_ms: u64) -> Option<u64> {
    if speaking_ms == 0 {
        return None;
    }
    Some((words as f64 / (speaking_ms as f64 / 60_000.0)).round() as u64)
}

fn local_date<Tz: TimeZone>(ms: i64, tz: &Tz) -> Option<NaiveDate> {
    DateTime::from_timestamp_millis(ms).map(|utc| utc.with_timezone(tz).date_naive())
}

fn month_start(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// First day of every bar of the period ending on `today`, oldest first. `oldest` is the date
/// of the oldest data, used by "all time".
pub fn bucket_starts(
    period: Period,
    today: NaiveDate,
    oldest: Option<NaiveDate>,
) -> Vec<NaiveDate> {
    let days = |n: u64| -> Vec<NaiveDate> {
        (0..n)
            .rev()
            .filter_map(|back| today.checked_sub_days(Days::new(back)))
            .collect()
    };
    let months = |n: u32| -> Vec<NaiveDate> {
        let this = month_start(today);
        (0..n)
            .rev()
            .filter_map(|back| this.checked_sub_months(Months::new(back)))
            .collect()
    };
    match period {
        Period::Days7 => days(7),
        Period::Days30 => days(30),
        Period::Months12 => months(12),
        Period::All => {
            let this = month_start(today);
            let first = oldest.map_or(this, month_start);
            let count =
                (this.year() - first.year()) * 12 + this.month() as i32 - first.month() as i32;
            months(
                u32::try_from(count)
                    .unwrap_or(0)
                    .saturating_add(1)
                    .min(MAX_MONTHS as u32),
            )
        }
    }
}

/// Computes the statistics of a period. `meetings` holds `(started_at_ms, ended_at_ms)`.
pub fn compute<Tz: TimeZone>(
    entries: &[HistoryEntry],
    meetings: &[(i64, Option<i64>)],
    period: Period,
    now_ms: i64,
    tz: &Tz,
) -> Stats {
    let today = local_date(now_ms, tz).unwrap_or_default();
    let oldest = entries
        .iter()
        .filter_map(|e| local_date(e.created_at_ms, tz))
        .min();
    let starts = bucket_starts(period, today, oldest);
    let first = if period == Period::All {
        None
    } else {
        starts.first().copied()
    };
    let in_period = |date: NaiveDate| first.is_none_or(|f| date >= f) && date <= today;
    let mut stats = Stats {
        buckets: starts
            .iter()
            .map(|&start| Bucket { start, words: 0 })
            .collect(),
        ..Stats::default()
    };
    let mut apps: HashMap<&str, usize> = HashMap::new();
    let mut languages: HashMap<&str, usize> = HashMap::new();
    for entry in entries {
        let Some(date) = local_date(entry.created_at_ms, tz) else {
            continue;
        };
        if !in_period(date) {
            continue;
        }
        let words = count_words(&entry.text);
        stats.dictations += 1;
        stats.words += words;
        stats.speaking_ms += u64::try_from(entry.duration_ms).unwrap_or(0);
        let key = if period.per_month() {
            month_start(date)
        } else {
            date
        };
        if let Some(bucket) = stats.buckets.iter_mut().find(|b| b.start == key) {
            bucket.words += words;
        }
        if let Some(app) = entry.target_app.as_deref().filter(|a| !a.is_empty()) {
            *apps.entry(app).or_default() += 1;
        }
        if let Some(lang) = entry.language.as_deref().filter(|l| !l.is_empty()) {
            *languages.entry(lang).or_default() += 1;
        }
    }
    for &(start, end) in meetings {
        if local_date(start, tz).is_some_and(in_period) {
            stats.meetings += 1;
            if let Some(end) = end {
                stats.meetings_ms += u64::try_from(end.saturating_sub(start)).unwrap_or(0);
            }
        }
    }
    stats.apps = ranked(apps, Some(TOP_APPS));
    stats.languages = ranked(languages, None);
    stats
}

/// Counts sorted by decreasing count then name.
fn ranked(counts: HashMap<&str, usize>, limit: Option<usize>) -> Vec<(String, usize)> {
    let mut list: Vec<(String, usize)> =
        counts.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if let Some(limit) = limit {
        list.truncate(limit);
    }
    list
}

/// Friendly name of a bundle identifier; unknown ones show their last component.
pub fn app_name(bundle_id: &str) -> String {
    match bundle_id {
        "com.apple.mail" => "Mail".to_owned(),
        "com.tinyspeck.slackmacgap" => "Slack".to_owned(),
        "com.apple.Notes" => "Notes".to_owned(),
        "com.microsoft.VSCode" => "VS Code".to_owned(),
        "com.google.Chrome" => "Chrome".to_owned(),
        "com.apple.Safari" => "Safari".to_owned(),
        "notion.id" => "Notion".to_owned(),
        "com.apple.MobileSMS" => "Messages".to_owned(),
        other => other.rsplit('.').next().unwrap_or(other).to_owned(),
    }
}

/// Which bar labels to print so that they do not overlap: every n-th one.
pub fn label_step(bars: usize, width: f32, min_spacing: f32) -> usize {
    if bars == 0 || width <= 0.0 {
        return 1;
    }
    let slot = width / bars as f32;
    (min_spacing / slot).ceil().max(1.0) as usize
}

#[derive(Default)]
pub struct StatsView {
    period: Period,
    stats: Stats,
    loaded: Option<(u64, Period)>,
    /// Dictations and meetings at the last reload (they do not change with each meeting line).
    loaded_data: Option<DataKey>,
}

/// Fingerprints of the dictations and the meetings, and the period shown.
type DataKey = ((i64, i64, i64), (i64, i64, i64), Period);

pub fn show(ui: &mut Ui, app: &mut CraftApp) {
    let mut view = std::mem::take(&mut app.stats);
    view.ui(ui, app);
    app.stats = view;
}

impl StatsView {
    fn reload(&mut self, app: &mut CraftApp) {
        let entries = match app.shared.storage.list_all_history() {
            Ok(rows) => rows,
            Err(_) => {
                app.notice = Some(app.t("common-error-generic"));
                Vec::new()
            }
        };
        let meetings: Vec<(i64, Option<i64>)> = app
            .shared
            .storage
            .list_meetings(None, ALL_MEETINGS, 0)
            .map(|rows| {
                rows.iter()
                    .map(|m| (m.started_at_ms, m.ended_at_ms))
                    .collect()
            })
            .unwrap_or_default();
        let now = chrono::Utc::now().timestamp_millis();
        self.stats = compute(&entries, &meetings, self.period, now, &Local);
        self.loaded = Some((app.state.data_version, self.period));
    }

    fn ui(&mut self, ui: &mut Ui, app: &mut CraftApp) {
        let t = theme::tokens(ui.ctx());
        if self.loaded != Some((app.state.data_version, self.period)) {
            let storage = &app.shared.storage;
            let key = storage
                .history_fingerprint()
                .ok()
                .zip(storage.meetings_fingerprint().ok())
                .map(|(h, m)| (h, m, self.period));
            if key.is_none() || key != self.loaded_data {
                self.reload(app);
                self.loaded_data = key;
            }
            self.loaded = Some((app.state.data_version, self.period));
        }
        widgets::page_title(ui, &t, &app.t("title-stats"));
        ui.add_space(space::S);
        let labels: Vec<String> = Period::ALL.iter().map(|p| app.t(p.key())).collect();
        let selected = Period::ALL
            .iter()
            .position(|p| *p == self.period)
            .unwrap_or(0);
        if let Some(index) = widgets::segmented(ui, &t, &labels, selected) {
            self.period = Period::ALL[index];
        }
        ui.add_space(space::S);
        ScrollArea::vertical()
            .id_salt("stats-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.stats.dictations == 0 && self.stats.meetings == 0 {
                    widgets::empty_state(
                        ui,
                        &t,
                        &app.t("stats-empty"),
                        Some(&app.t("stats-empty-body")),
                    );
                    return;
                }
                ui.add_space(space::S);
                tiles(ui, app, &t, &self.stats);
                chart_card(ui, app, &t, &self.stats, self.period);
                if !self.stats.apps.is_empty() {
                    widgets::section_header(ui, &t, &app.t("stats-apps"));
                    apps_card(ui, app, &t, &self.stats);
                }
                if !self.stats.languages.is_empty() {
                    widgets::section_header(ui, &t, &app.t("stats-languages"));
                    ui.horizontal_wrapped(|ui| {
                        for (code, count) in &self.stats.languages {
                            let name = language_name(app, code);
                            widgets::tag(ui, &t, &format!("{name} · {count}"), TagKind::Lilac);
                        }
                    });
                }
                ui.add_space(space::XL);
            });
    }
}

fn language_name(app: &CraftApp, code: &str) -> String {
    let lower = code.to_lowercase();
    if KNOWN_LANGUAGES.contains(&lower.as_str()) {
        app.t(&format!("lang-name-{lower}"))
    } else {
        lower.to_uppercase()
    }
}

fn duration_text(app: &CraftApp, ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes >= 60 {
        app.t_args(
            "stats-duration-hm",
            &[("hours", num(minutes / 60)), ("minutes", num(minutes % 60))],
        )
    } else {
        app.t_args("stats-duration-m", &[("minutes", num(minutes))])
    }
}

fn tiles(ui: &mut Ui, app: &CraftApp, t: &Tokens, stats: &Stats) {
    let has_dictations = stats.dictations > 0;
    let value = |text: String| {
        if has_dictations {
            text
        } else {
            NO_DATA.to_owned()
        }
    };
    let rows = [
        [
            (t.pink, value(stats.words.to_string()), app.t("stats-words")),
            (
                t.sun,
                value(stats.dictations.to_string()),
                app.t("stats-dictations"),
            ),
            (
                t.mint,
                value(stats.minutes_saved().to_string()),
                app.t("stats-saved"),
            ),
        ],
        [
            (
                t.lilac,
                stats
                    .wpm()
                    .map_or_else(|| NO_DATA.to_owned(), |w| w.to_string()),
                app.t("stats-wpm"),
            ),
            (t.pink, stats.meetings.to_string(), app.t("stats-meetings")),
            (
                t.sun,
                duration_text(app, stats.meetings_ms),
                app.t("stats-meetings-time"),
            ),
        ],
    ];
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            ui.add_space(space::S);
        }
        ui.columns(row.len(), |columns| {
            for (column, (fill, value, label)) in columns.iter_mut().zip(row) {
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
}

fn chart_card(ui: &mut Ui, app: &CraftApp, t: &Tokens, stats: &Stats, period: Period) {
    let title = if period.per_month() {
        "stats-chart-months"
    } else {
        "stats-chart-days"
    };
    widgets::section_header(ui, t, &app.t(title));
    ui.add_space(space::XS);
    widgets::card(ui, t, |ui| {
        bar_chart(ui, app, t, &stats.buckets, period.per_month())
    });
}

fn bar_chart(ui: &mut Ui, app: &CraftApp, t: &Tokens, buckets: &[Bucket], per_month: bool) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, CHART_HEIGHT + AXIS_HEIGHT), Sense::hover());
    if buckets.is_empty() {
        return;
    }
    let pattern = app.t(if per_month {
        "stats-month-format"
    } else {
        "stats-day-format"
    });
    let max = buckets.iter().map(|b| b.words).max().unwrap_or(0).max(1);
    let slot = width / buckets.len() as f32;
    let bar_width = (slot * 0.62).clamp(2.0, 36.0);
    let step = label_step(buckets.len(), width, 44.0);
    let base = rect.top() + CHART_HEIGHT;
    let painter = ui.painter_at(rect);
    painter.line_segment(
        [pos2(rect.left(), base), pos2(rect.right(), base)],
        t.hairline(),
    );
    for (index, bucket) in buckets.iter().enumerate() {
        let center = rect.left() + slot * (index as f32 + 0.5);
        let slot_rect = egui::Rect::from_min_max(
            pos2(center - slot / 2.0, rect.top()),
            pos2(center + slot / 2.0, rect.bottom()),
        );
        let label = bucket.start.format(&pattern).to_string();
        let response = ui.interact(
            slot_rect,
            ui.make_persistent_id(("stats-bar", index)),
            Sense::hover(),
        );
        let height = if bucket.words == 0 {
            2.0
        } else {
            (CHART_HEIGHT - space::S) * bucket.words as f32 / max as f32
        }
        .max(2.0);
        let color = if bucket.words == 0 {
            t.line
        } else if response.hovered() {
            t.pink
        } else {
            t.violet
        };
        let bar = egui::Rect::from_min_max(
            pos2(center - bar_width / 2.0, base - height),
            pos2(center + bar_width / 2.0, base),
        );
        painter.rect_filled(bar, (bar_width / 3.0).min(8.0), color);
        if index % step == 0 {
            ui.painter().text(
                pos2(center, base + space::XS),
                egui::Align2::CENTER_TOP,
                &label,
                egui::FontId::new(size::SMALL - 1.0, theme::medium()),
                t.muted,
            );
        }
        response.on_hover_text(app.t_args(
            "stats-chart-hover",
            &[("label", label.into()), ("words", num(bucket.words as u64))],
        ));
    }
}

fn apps_card(ui: &mut Ui, app: &CraftApp, t: &Tokens, stats: &Stats) {
    let max = stats.apps.iter().map(|(_, c)| *c).max().unwrap_or(1).max(1);
    widgets::card(ui, t, |ui| {
        for (index, (bundle, count)) in stats.apps.iter().enumerate() {
            if index > 0 {
                ui.add_space(space::S);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                let name_width = 110.0;
                ui.add_sized(
                    [name_width, 20.0],
                    egui::Label::new(
                        RichText::new(app_name(bundle))
                            .size(size::BODY)
                            .color(t.ink),
                    )
                    .truncate(),
                );
                let count_text = app.t_args("stats-apps-count", &[("count", num(*count as u64))]);
                let galley = ui.painter().layout_no_wrap(
                    count_text.clone(),
                    egui::FontId::new(size::SMALL, theme::medium()),
                    t.muted,
                );
                let bar_max = (ui.available_width() - galley.size().x - space::M).max(20.0);
                let (rect, _) = ui.allocate_exact_size(vec2(bar_max, 14.0), Sense::hover());
                let fraction = *count as f32 / max as f32;
                let fill =
                    egui::Rect::from_min_size(rect.min, vec2((bar_max * fraction).max(6.0), 14.0));
                ui.painter().rect_filled(fill, 7.0, t.violet);
                ui.label(widgets::small_muted(t, count_text));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, Utc};
    use cv_domain::ids::HistoryId;

    fn ms(y: i32, m: u32, d: u32, h: u32) -> i64 {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0)
            .unwrap()
            .timestamp_millis()
    }

    fn entry(
        at: i64,
        text: &str,
        duration_ms: i64,
        app: Option<&str>,
        lang: Option<&str>,
    ) -> HistoryEntry {
        HistoryEntry {
            id: HistoryId(1),
            created_at_ms: at,
            text: text.to_owned(),
            raw_text: text.to_owned(),
            engine: "e".to_owned(),
            language: lang.map(str::to_owned),
            duration_ms,
            target_app: app.map(str::to_owned),
            pasted: true,
            audio_path: None,
        }
    }

    #[test]
    fn wpm_needs_speaking_time() {
        assert_eq!(words_per_minute(100, 0), None);
        assert_eq!(words_per_minute(120, 60_000), Some(120));
        assert_eq!(words_per_minute(50, 30_000), Some(100));
    }

    #[test]
    fn day_buckets_end_today() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
        let starts = bucket_starts(Period::Days7, today, None);
        assert_eq!(starts.len(), 7);
        assert_eq!(starts[6], today);
        assert_eq!(starts[0], NaiveDate::from_ymd_opt(2026, 2, 24).unwrap());
    }

    #[test]
    fn month_buckets_cross_the_year() {
        let today = NaiveDate::from_ymd_opt(2026, 2, 15).unwrap();
        let starts = bucket_starts(Period::Months12, today, None);
        assert_eq!(starts.len(), 12);
        assert_eq!(starts[0], NaiveDate::from_ymd_opt(2025, 3, 1).unwrap());
        assert_eq!(starts[11], NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());
    }

    #[test]
    fn all_time_starts_at_the_oldest_month() {
        let today = NaiveDate::from_ymd_opt(2026, 2, 15).unwrap();
        let oldest = NaiveDate::from_ymd_opt(2025, 11, 20);
        let starts = bucket_starts(Period::All, today, oldest);
        assert_eq!(starts.len(), 4);
        assert_eq!(starts[0], NaiveDate::from_ymd_opt(2025, 11, 1).unwrap());
        assert_eq!(bucket_starts(Period::All, today, None).len(), 1);
    }

    #[test]
    fn counts_words_per_local_day() {
        let tz = FixedOffset::east_opt(2 * 3600).unwrap();
        let now = ms(2026, 3, 2, 12);
        // 23:30 UTC on March 1st is already March 2nd at 01:30 in UTC+2.
        let entries = [
            entry(
                ms(2026, 3, 1, 23) + 1_800_000,
                "a b c",
                6_000,
                Some("com.apple.mail"),
                Some("fr"),
            ),
            entry(
                ms(2026, 3, 1, 9),
                "d e",
                4_000,
                Some("com.apple.mail"),
                Some("en"),
            ),
            entry(ms(2026, 1, 1, 9), "old old old", 1_000, None, None),
        ];
        let stats = compute(&entries, &[], Period::Days7, now, &tz);
        assert_eq!(stats.dictations, 2);
        assert_eq!(stats.words, 5);
        assert_eq!(stats.speaking_ms, 10_000);
        assert_eq!(stats.buckets[6].words, 3);
        assert_eq!(stats.buckets[5].words, 2);
        assert_eq!(stats.wpm(), Some(30));
        let all = compute(&entries, &[], Period::All, now, &tz);
        assert_eq!(all.dictations, 3);
        assert_eq!(all.buckets.len(), 3);
        assert_eq!(all.buckets[0].words, 3);
        assert_eq!(all.buckets[2].words, 5);
    }

    #[test]
    fn ranks_apps_and_languages() {
        let now = ms(2026, 3, 2, 12);
        let mut entries = Vec::new();
        for (app, n) in [
            ("a.A", 3),
            ("a.B", 3),
            ("a.C", 1),
            ("a.D", 1),
            ("a.E", 1),
            ("a.F", 1),
        ] {
            for _ in 0..n {
                entries.push(entry(now - 1000, "x", 1, Some(app), Some("fr")));
            }
        }
        entries.push(entry(now - 1000, "x", 1, Some(""), Some("en")));
        let stats = compute(&entries, &[], Period::Days7, now, &Utc);
        assert_eq!(stats.apps.len(), 5);
        assert_eq!(stats.apps[0], ("a.A".to_owned(), 3));
        assert_eq!(stats.apps[1], ("a.B".to_owned(), 3));
        assert_eq!(stats.apps[2].0, "a.C");
        assert_eq!(
            stats.languages,
            vec![("fr".to_owned(), 10), ("en".to_owned(), 1)]
        );
    }

    #[test]
    fn sums_meetings_of_the_period() {
        let now = ms(2026, 3, 2, 12);
        let meetings = [
            (ms(2026, 3, 1, 9), Some(ms(2026, 3, 1, 10))),
            (ms(2026, 3, 2, 9), None),
            (ms(2025, 1, 1, 9), Some(ms(2025, 1, 1, 11))),
        ];
        let stats = compute(&[], &meetings, Period::Days30, now, &Utc);
        assert_eq!(stats.meetings, 2);
        assert_eq!(stats.meetings_ms, 3_600_000);
        assert_eq!(compute(&[], &meetings, Period::All, now, &Utc).meetings, 3);
    }

    #[test]
    fn friendly_app_names() {
        assert_eq!(app_name("com.apple.mail"), "Mail");
        assert_eq!(app_name("com.microsoft.VSCode"), "VS Code");
        assert_eq!(app_name("com.example.Tool"), "Tool");
        assert_eq!(app_name("plain"), "plain");
    }

    #[test]
    fn label_step_avoids_overlap() {
        assert_eq!(label_step(7, 700.0, 44.0), 1);
        assert_eq!(label_step(30, 600.0, 44.0), 3);
        assert_eq!(label_step(0, 600.0, 44.0), 1);
    }
}
