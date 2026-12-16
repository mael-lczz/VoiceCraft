//! Development tour: when `VOICECRAFT_SNAPSHOT_DIR` is set, the window walks through every
//! screen, saves a PNG of each into that folder, then quits. Used to check layouts without
//! screen-recording permission. `VOICECRAFT_SNAPSHOT_SIZE=760x520` sets the window size.
//! Inactive otherwise.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{ColorImage, Context, ThemePreference};

use crate::app::{CraftApp, Section};
use crate::views::meetings::MeetingTab;
use crate::views::settings::SettingsTab;

#[derive(Debug, Clone, Copy)]
enum Screen {
    Onboarding(usize),
    Section(Section),
    MeetingDetail,
    MeetingTranscript,
    MeetingPlayer,
    MeetingLineEdit,
    MeetingRetranscribing,
    MeetingTab(MeetingTab),
    /// The newest meeting, whose summary could not be written.
    SummaryFailed,
    PromptsChat,
    AskAll,
    Search,
    HistorySelected,
    DeleteDialog,
    MeetingsSelected,
    MergeDialog,
    Settings(SettingsTab),
}

const STEPS: &[(&str, Screen, bool)] = &[
    ("00-onboarding-name", Screen::Onboarding(0), false),
    ("01-onboarding-permissions", Screen::Onboarding(1), false),
    ("02-onboarding-model", Screen::Onboarding(2), false),
    ("03-onboarding-try", Screen::Onboarding(3), false),
    ("04-home", Screen::Section(Section::Home), false),
    ("05-meetings", Screen::Section(Section::Meetings), false),
    ("06-meeting-detail", Screen::MeetingDetail, false),
    ("07-history", Screen::Section(Section::History), false),
    ("08-vocabulary", Screen::Section(Section::Vocabulary), false),
    (
        "09-settings-general",
        Screen::Settings(SettingsTab::General),
        false,
    ),
    (
        "10-settings-dictation",
        Screen::Settings(SettingsTab::Dictation),
        false,
    ),
    (
        "11-settings-meetings",
        Screen::Settings(SettingsTab::Meetings),
        false,
    ),
    ("11b-settings-ai", Screen::Settings(SettingsTab::Ai), false),
    (
        "12-settings-prompts",
        Screen::Settings(SettingsTab::Prompts),
        false,
    ),
    (
        "13-settings-history",
        Screen::Settings(SettingsTab::Data),
        false,
    ),
    (
        "14-settings-permissions",
        Screen::Settings(SettingsTab::Permissions),
        false,
    ),
    ("15-home-dark", Screen::Section(Section::Home), true),
    ("16-meetings-dark", Screen::Section(Section::Meetings), true),
    (
        "17-settings-general-dark",
        Screen::Settings(SettingsTab::General),
        true,
    ),
    ("18-history-selected", Screen::HistorySelected, false),
    ("19-meetings-selected", Screen::MeetingsSelected, false),
    ("20-merge-dialog", Screen::MergeDialog, false),
    ("21-meeting-transcript", Screen::MeetingTranscript, false),
    ("21b-meeting-player", Screen::MeetingPlayer, false),
    ("21c-meeting-line-edit", Screen::MeetingLineEdit, false),
    (
        "21d-meeting-retranscribing",
        Screen::MeetingRetranscribing,
        false,
    ),
    ("21e-meeting-line-edit-dark", Screen::MeetingLineEdit, true),
    ("22-history-selected-dark", Screen::HistorySelected, true),
    (
        "23-meeting-transcript-dark",
        Screen::MeetingTranscript,
        true,
    ),
    (
        "36-meeting-transcript-tab",
        Screen::MeetingTab(MeetingTab::Transcript),
        false,
    ),
    (
        "24-meeting-summary",
        Screen::MeetingTab(MeetingTab::Summary),
        false,
    ),
    (
        "25-meeting-notes",
        Screen::MeetingTab(MeetingTab::Notes),
        false,
    ),
    (
        "26-meeting-chat",
        Screen::MeetingTab(MeetingTab::Chat),
        false,
    ),
    ("28-settings-prompts-chat", Screen::PromptsChat, false),
    ("29-meetings-ask-all", Screen::AskAll, false),
    ("35-search", Screen::Search, false),
    ("30-files", Screen::Section(Section::Files), false),
    (
        "34-settings-transcription",
        Screen::Settings(SettingsTab::Transcription),
        false,
    ),
    ("31-files-dark", Screen::Section(Section::Files), true),
    ("32-stats", Screen::Section(Section::Stats), false),
    ("33-stats-dark", Screen::Section(Section::Stats), true),
    ("37-delete-dialog", Screen::DeleteDialog, false),
    ("39-meeting-summary-failed", Screen::SummaryFailed, false),
    ("38-delete-dialog-dark", Screen::DeleteDialog, true),
    (
        "27-meeting-chat-dark",
        Screen::MeetingTab(MeetingTab::Chat),
        true,
    ),
];

/// Frames to wait after switching screens before capturing (layout settles, lists load).
const SETTLE_FRAMES: u32 = 12;

/// State of the tour.
#[derive(Debug)]
pub struct Tour {
    dir: PathBuf,
    step: usize,
    frames: u32,
    waiting: Option<Arc<std::sync::Mutex<Option<Arc<ColorImage>>>>>,
}

impl Tour {
    /// Starts a tour if `VOICECRAFT_SNAPSHOT_DIR` is set.
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("VOICECRAFT_SNAPSHOT_DIR")?);
        std::fs::create_dir_all(&dir).ok()?;
        Some(Self {
            dir,
            step: 0,
            frames: 0,
            waiting: None,
        })
    }

    fn apply(app: &mut CraftApp, ctx: &Context, screen: Screen, dark: bool) {
        ctx.set_theme(if dark {
            ThemePreference::Dark
        } else {
            ThemePreference::Light
        });
        app.search.open = false;
        app.shared.state.update(|s| s.retranscription = None);
        match screen {
            Screen::Onboarding(step) => {
                app.onboarding_forced = true;
                app.onboarding.set_step(step);
            }
            Screen::Section(section) => {
                app.onboarding_forced = false;
                app.section = section;
                app.meetings.open = None;
            }
            Screen::MeetingDetail => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.requested_meeting = app.meetings.first_meeting_id();
            }
            Screen::MeetingTranscript => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.requested_meeting = app.meetings.last_meeting_id();
            }
            Screen::MeetingPlayer => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.requested_meeting = app.meetings.last_meeting_id();
                app.meetings.tour_tab(MeetingTab::Transcript);
                if let Some(id) = app.requested_meeting
                    && let Some(path) = cv_storage::audio::audio_file(&app.shared.paths, id)
                {
                    crate::player::open_paused(app, &path, 0.35);
                }
            }
            Screen::MeetingLineEdit => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.requested_meeting = app.meetings.last_meeting_id();
                app.meetings.tour_tab(MeetingTab::Transcript);
                app.meetings.tour_line_edit();
            }
            Screen::MeetingRetranscribing => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.requested_meeting = app.meetings.last_meeting_id();
                app.meetings.tour_tab(MeetingTab::Transcript);
                if let Some(meeting) = app.requested_meeting {
                    app.shared.state.update(|s| {
                        s.retranscription = Some(cv_domain::app::Retranscription {
                            meeting,
                            progress: 0.42,
                            recovering: false,
                        });
                    });
                }
            }
            Screen::MeetingTab(tab) => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.requested_meeting = app.meetings.last_meeting_id();
                app.meetings.tour_tab(tab);
            }
            Screen::SummaryFailed => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.requested_meeting = app.meetings.first_meeting_id();
                app.meetings.tour_tab(MeetingTab::Summary);
            }
            Screen::Search => {
                app.onboarding_forced = false;
                app.section = Section::Home;
                app.search.tour("legal");
            }
            Screen::AskAll => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.meetings.open = None;
                app.meetings.ask_all = true;
            }
            Screen::PromptsChat => {
                app.onboarding_forced = false;
                app.section = Section::Settings;
                app.settings_view.set_tab(SettingsTab::Prompts);
                app.settings_view.tour_show_chat();
            }
            Screen::HistorySelected => {
                app.onboarding_forced = false;
                app.section = Section::History;
                app.history.tour_select(2);
            }
            Screen::DeleteDialog => {
                app.onboarding_forced = false;
                app.section = Section::History;
                app.history.tour_confirm_delete(2);
            }
            Screen::MeetingsSelected | Screen::MergeDialog => {
                app.onboarding_forced = false;
                app.section = Section::Meetings;
                app.meetings.open = None;
                let mut view = std::mem::take(&mut app.meetings);
                view.tour_select_all(app, matches!(screen, Screen::MergeDialog));
                app.meetings = view;
            }
            Screen::Settings(tab) => {
                app.onboarding_forced = false;
                app.section = Section::Settings;
                app.settings_view.set_tab(tab);
            }
        }
    }

    /// Advances the tour by one frame.
    pub fn frame(&mut self, app: &mut CraftApp, ctx: &Context) {
        ctx.request_repaint();
        let Some(&(name, screen, dark)) = STEPS.get(self.step) else {
            std::process::exit(0);
        };
        if let Some(slot) = &self.waiting {
            let image = slot.lock().ok().and_then(|mut s| s.take());
            if let Some(image) = image {
                save_png(&self.dir.join(format!("{name}.png")), &image);
                self.waiting = None;
                self.step += 1;
                self.frames = 0;
            }
            return;
        }
        if self.frames == 0 {
            if self.step == 0
                && let Some((w, h)) = std::env::var("VOICECRAFT_SNAPSHOT_SIZE")
                    .ok()
                    .and_then(|v| {
                        v.split_once('x')
                            .map(|(w, h)| (w.parse().ok(), h.parse().ok()))
                    })
                    .and_then(|(w, h)| Some((w?, h?)))
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            }
            Self::apply(app, ctx, screen, dark);
        }
        self.frames += 1;
        if self.frames >= SETTLE_FRAMES {
            let slot = Arc::new(std::sync::Mutex::new(None));
            let target = slot.clone();
            ctx.request_screenshot(move |image| {
                if let Ok(mut s) = target.lock() {
                    *s = Some(image);
                }
            });
            self.waiting = Some(slot);
        }
    }
}

fn save_png(path: &std::path::Path, image: &ColorImage) {
    let Ok(file) = std::fs::File::create(path) else {
        return;
    };
    let [w, h] = image.size;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let Ok(mut writer) = encoder.write_header() else {
        return;
    };
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let _ = writer.write_image_data(&bytes);
}
