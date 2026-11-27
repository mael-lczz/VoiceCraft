//! The eframe application: shell, sidebar, shortcuts and shared helpers for the views.

use std::time::{Duration, Instant};

use cv_domain::MeetingId;
use cv_domain::Settings;
use cv_domain::app::{Command, FocusTarget, LiveState};
use cv_domain::settings::UiLanguage;
use cv_i18n::{Arg, I18n, Lang};
use egui::{Context, Frame, Key, Margin, Modifiers, Panel, Stroke, Ui, ViewportCommand};

use crate::panel::PanelState;
use crate::theme::{self, SIDEBAR_WIDTH, space};
use crate::views::history::HistoryView;
use crate::views::home::HomeView;
use crate::views::meetings::MeetingsView;
use crate::views::onboarding::OnboardingView;
use crate::views::settings::SettingsView;
use crate::views::vocabulary::VocabView;
use crate::views::{self};
use crate::widgets;
use crate::{UiContext, UiError};

/// How long "Copied" stays on a button.
const COPIED_FEEDBACK: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Home,
    Meetings,
    History,
    Vocabulary,
    Settings,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Home,
        Section::Meetings,
        Section::History,
        Section::Vocabulary,
        Section::Settings,
    ];

    const SHORTCUT_KEYS: [Key; 5] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
}

/// `UiLanguage::System` resolves to the system language.
pub fn resolve_language(setting: UiLanguage, system: Lang) -> Lang {
    match setting {
        UiLanguage::System => system,
        UiLanguage::En => Lang::En,
        UiLanguage::Fr => Lang::Fr,
    }
}

pub struct CraftApp {
    pub shared: UiContext,
    pub i18n: I18n,
    /// Snapshot refreshed before every frame.
    pub state: LiveState,
    pub settings: Settings,
    pub section: Section,
    /// Meeting asked for by `FocusTarget::MeetingWindow` (the Meetings view opens it later).
    pub requested_meeting: Option<MeetingId>,
    /// Onboarding requested again by a service although it was completed.
    pub onboarding_forced: bool,
    /// Error line shown above the content, already translated.
    pub notice: Option<String>,
    pub home: HomeView,
    pub history: HistoryView,
    pub vocab: VocabView,
    pub onboarding: OnboardingView,
    pub meetings: MeetingsView,
    pub settings_view: SettingsView,
    pub panel: PanelState,
    copied: Option<(i64, Instant)>,
    seen_focus: Option<(FocusTarget, u64)>,
    applied_theme: Option<cv_domain::settings::Theme>,
    tour: Option<crate::snapshot::Tour>,
}

impl CraftApp {
    pub fn new(shared: UiContext) -> Result<Self, UiError> {
        let settings = shared.settings_snapshot();
        let lang = resolve_language(settings.ui_language, shared.system_language);
        Ok(Self {
            i18n: I18n::new(lang)?,
            state: shared.state.get(),
            settings,
            shared,
            section: Section::Home,
            requested_meeting: None,
            onboarding_forced: false,
            notice: None,
            home: HomeView::default(),
            history: HistoryView::default(),
            vocab: VocabView::default(),
            onboarding: OnboardingView::default(),
            meetings: MeetingsView::default(),
            settings_view: SettingsView::default(),
            panel: PanelState::default(),
            copied: None,
            seen_focus: None,
            applied_theme: None,
            tour: crate::snapshot::Tour::from_env(),
        })
    }

    pub fn t(&self, key: &str) -> String {
        self.i18n.t(key)
    }

    pub fn t_args(&self, key: &str, args: &[(&str, Arg)]) -> String {
        self.i18n.t_args(key, args)
    }

    /// Sends a command to the services. A closed channel only happens during shutdown.
    pub fn send(&self, command: Command) {
        let _ = self.shared.commands.send(command);
    }

    /// Applies an edit to the settings, saves it, and tells the services.
    pub fn edit_settings(&mut self, edit: impl FnOnce(&mut Settings)) {
        let mut new = self.settings.clone();
        edit(&mut new);
        if new == self.settings {
            return;
        }
        if cv_storage::save_settings(&self.shared.paths, &new).is_err() {
            self.notice = Some(self.t("common-error-generic"));
            return;
        }
        match self.shared.settings.write() {
            Ok(mut guard) => *guard = new.clone(),
            Err(poisoned) => *poisoned.into_inner() = new.clone(),
        }
        self.settings = new.clone();
        self.send(Command::SettingsChanged(Box::new(new)));
    }

    /// Puts text on the clipboard and remembers which button to label "Copied".
    pub fn copy_text(&mut self, ctx: &Context, id: i64, text: &str) {
        ctx.copy_text(text.to_owned());
        self.copied = Some((id, Instant::now()));
    }

    pub fn is_copied(&self, ctx: &Context, id: i64) -> bool {
        match self.copied {
            Some((copied_id, at)) if copied_id == id => {
                let elapsed = at.elapsed();
                if elapsed < COPIED_FEEDBACK {
                    ctx.request_repaint_after(COPIED_FEEDBACK - elapsed);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn section_label(&self, section: Section) -> String {
        match section {
            Section::Home => self.t("nav-home"),
            Section::Meetings => self.t("nav-meetings"),
            Section::History => self.t("nav-history"),
            Section::Vocabulary => self.t("nav-vocabulary"),
            Section::Settings => self.t("nav-settings"),
        }
    }

    pub fn showing_onboarding(&self) -> bool {
        !self.settings.onboarding_done || self.onboarding_forced
    }

    /// Reads the shared state, applies the language, the theme and focus requests.
    fn refresh(&mut self, ctx: &Context) {
        self.state = self.shared.state.get();
        self.settings = self.shared.settings_snapshot();

        let lang = resolve_language(self.settings.ui_language, self.shared.system_language);
        if lang != self.i18n.lang()
            && let Ok(i18n) = I18n::new(lang)
        {
            self.i18n = i18n;
        }
        if self.applied_theme != Some(self.settings.theme) {
            ctx.set_theme(theme::preference(self.settings.theme));
            self.applied_theme = Some(self.settings.theme);
        }
        self.handle_focus_request(ctx);
    }

    fn handle_focus_request(&mut self, ctx: &Context) {
        if self.state.focus_request == self.seen_focus {
            return;
        }
        self.seen_focus = self.state.focus_request;
        let Some((target, _)) = self.seen_focus else {
            return;
        };
        match target {
            FocusTarget::Main => {}
            FocusTarget::MeetingList => {
                self.section = Section::Meetings;
                self.requested_meeting = None;
                self.meetings.open = None;
            }
            FocusTarget::MeetingWindow(id) => {
                self.section = Section::Meetings;
                self.requested_meeting = Some(id);
            }
            FocusTarget::Onboarding => {
                self.onboarding_forced = true;
                self.onboarding = OnboardingView::default();
            }
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        for (section, key) in Section::ALL.into_iter().zip(Section::SHORTCUT_KEYS) {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
                self.section = section;
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.section = Section::History;
            self.history.focus_search = true;
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let t = theme::tokens(ui.ctx());
        let frame = Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(theme::BORDER_WIDTH, t.border))
            .inner_margin(Margin::same(space::M as i8));
        Panel::left("sidebar")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(frame)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = space::XS;
                ui.add_space(space::S);
                for section in Section::ALL {
                    let label = self.section_label(section);
                    if widgets::nav_item(ui, &t, &label, self.section == section).clicked() {
                        self.section = section;
                    }
                }
            });
    }

    fn notice_banner(&mut self, ui: &mut Ui) {
        let Some(text) = self.notice.clone() else {
            return;
        };
        let t = theme::tokens(ui.ctx());
        ui.horizontal(|ui| {
            ui.label(widgets::error_text(&t, text));
            if ui
                .add(widgets::secondary_button(&t, &self.t("common-close")))
                .clicked()
            {
                self.notice = None;
            }
        });
    }

    fn content(&mut self, ui: &mut Ui) {
        match self.section {
            Section::Home => views::home::show(ui, self),
            Section::Meetings => views::meetings::show(ui, self),
            Section::History => views::history::show(ui, self),
            Section::Vocabulary => views::vocabulary::show(ui, self),
            Section::Settings => views::settings::show(ui, self),
        }
    }
}

impl eframe::App for CraftApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.refresh(ctx);
        if let Some(mut tour) = self.tour.take() {
            tour.frame(self, ctx);
            self.tour = Some(tour);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // The window only hides; quitting goes through `Command::Quit`.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        let t = theme::tokens(&ctx);
        let onboarding = self.showing_onboarding();
        if !onboarding {
            self.handle_shortcuts(&ctx);
            self.sidebar(ui);
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(t.bg))
            .show(ui, |ui| {
                widgets::content_column(ui, |ui| {
                    self.notice_banner(ui);
                    if onboarding {
                        views::onboarding::show(ui, self);
                    } else {
                        self.content(ui);
                    }
                });
            });
        self.show_meeting_panel(&ctx);
    }
}
