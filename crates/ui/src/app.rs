//! The eframe application: shell, sidebar, shortcuts and shared helpers for the views.

use std::time::{Duration, Instant};

use cv_domain::MeetingId;
use cv_domain::Settings;
use cv_domain::app::{Command, FocusTarget, LiveState, ShortcutCapture};
use cv_domain::settings::UiLanguage;
use cv_i18n::{Arg, I18n, Lang};
use egui::{
    Align, Context, FontId, Frame, Key, Layout, Margin, Modifiers, Panel, RichText, TextureHandle,
    Ui, ViewportCommand, vec2,
};

use crate::panel::PanelState;
use crate::theme::{self, SIDEBAR_WIDTH, size, space};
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
    Files,
    History,
    Stats,
    Vocabulary,
    Settings,
}

impl Section {
    pub const ALL: [Section; 7] = [
        Section::Home,
        Section::Meetings,
        Section::Files,
        Section::History,
        Section::Stats,
        Section::Vocabulary,
        Section::Settings,
    ];

    const SHORTCUT_KEYS: [Key; 7] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
    ];

    /// Icon shown before the name in the sidebar.
    pub fn icon(self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self {
            Section::Home => Icon::Home,
            Section::Meetings => Icon::Meetings,
            Section::Files => Icon::File,
            Section::History => Icon::History,
            Section::Stats => Icon::Clock,
            Section::Vocabulary => Icon::Vocabulary,
            Section::Settings => Icon::Settings,
        }
    }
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
    pub files: crate::views::files::FilesView,
    pub search: crate::views::search::SearchView,
    /// Model waiting for the "uninstall" confirmation (Settings › Transcription).
    pub settings_view_uninstall: Option<cv_domain::TranscriptionModel>,
    pub stats: crate::views::stats::StatsView,
    pub settings_view: SettingsView,
    pub panel: PanelState,
    /// Meeting notes being typed, shared by the main window and the floating panel.
    pub notes: crate::notes::Notes,
    /// The meeting recording being listened to in the app (see `player`).
    pub playback: Option<crate::player::Playback>,
    /// Application icon, uploaded on the first frame.
    icon: Option<TextureHandle>,
    icon_loaded: bool,
    copied: Option<(i64, Instant)>,
    seen_focus: Option<(FocusTarget, u64)>,
    /// Time of the last meeting alert put in `notice`.
    seen_alert: Option<u64>,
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
            files: crate::views::files::FilesView::default(),
            search: crate::views::search::SearchView::default(),
            settings_view_uninstall: None,
            stats: crate::views::stats::StatsView::default(),
            settings_view: SettingsView::default(),
            panel: PanelState::default(),
            notes: crate::notes::Notes::default(),
            playback: None,
            icon: None,
            icon_loaded: false,
            copied: None,
            seen_focus: None,
            seen_alert: None,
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

    /// Default label of the other participant number `number` (1-based): "Person 2".
    pub fn person_label(&self, number: u32) -> String {
        self.t_args(
            "meeting-speaker-person",
            &[("number", Arg::Num(f64::from(number)))],
        )
    }

    /// Sends a command to the services. A closed channel only happens during shutdown.
    pub fn send(&self, command: Command) {
        let _ = self.shared.commands.send(command);
    }

    /// Label of the user's side in meetings: their first name, or "Me".
    pub fn me_label(&self) -> String {
        self.settings
            .user_name()
            .map_or_else(|| self.t("meeting-speaker-me"), str::to_owned)
    }

    /// Tells every screen that stored data changed. The shared counter must move: the window's
    /// own copy of the state is replaced at the start of each frame.
    pub fn data_changed(&mut self) {
        self.shared.state.update(|s| s.data_version += 1);
        self.state.data_version = self.shared.state.get().data_version;
        if let Some(ctx) = self.shared.egui_slot.get() {
            ctx.request_repaint();
        }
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
            Section::Files => self.t("nav-files"),
            Section::History => self.t("nav-history"),
            Section::Stats => self.t("nav-stats"),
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
        let zoom = self.settings.ui_scale.factor();
        if (ctx.zoom_factor() - zoom).abs() > f32::EPSILON {
            ctx.set_zoom_factor(zoom);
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
            FocusTarget::MeetingPanel(id) => {
                // Only the floating panel comes back; the main window is left as it is.
                self.panel.reopen_for(id);
                ctx.request_repaint();
                return;
            }
            FocusTarget::Onboarding => {
                self.onboarding_forced = true;
                self.onboarding = OnboardingView::default();
            }
        }
        self.show_main_window(ctx);
    }

    /// Puts the main window away. It becomes invisible and click-through instead of hidden:
    /// a hidden window gets no display cycles, which would freeze the floating meeting panel
    /// (drawn from the main window's frames) and stop it from reopening.
    pub fn hide_main_window(&self) {
        cv_platform_macos::shell::set_window_ghost(&self.t("app-name"), true);
        cv_platform_macos::shell::deactivate_app();
    }

    /// Brings the main window back and gives it the keyboard.
    pub fn show_main_window(&self, ctx: &Context) {
        cv_platform_macos::shell::set_window_ghost(&self.t("app-name"), false);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        cv_platform_macos::shell::activate_app();
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        for (section, key) in Section::ALL.into_iter().zip(Section::SHORTCUT_KEYS) {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
                self.section = section;
            }
        }
        // Interface size: ⌘+ / ⌘− step through the sizes, ⌘0 comes back to the usual one.
        let (bigger, smaller, reset) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::Plus)
                    || i.consume_key(Modifiers::COMMAND, Key::Equals),
                i.consume_key(Modifiers::COMMAND, Key::Minus),
                i.consume_key(Modifiers::COMMAND, Key::Num0),
            )
        });
        if bigger || smaller {
            let next = self.settings.ui_scale.step(bigger);
            self.edit_settings(|s| s.ui_scale = next);
        } else if reset {
            self.edit_settings(|s| s.ui_scale = cv_domain::settings::UiScale::default());
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.search.show_window();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.section = Section::History;
            self.history.focus_search = true;
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let t = theme::tokens(ui.ctx());
        if !self.icon_loaded {
            self.icon = theme::load_icon(ui.ctx());
            self.icon_loaded = true;
        }
        let frame = Frame::new()
            .fill(t.surface_alt)
            .inner_margin(Margin::same(space::L as i8));
        Panel::left("sidebar")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(frame)
            .show(ui, |ui| {
                // The window buttons sit above the name, in the clear title bar.
                ui.add_space(widgets::titlebar_height(ui.ctx()));
                self.brand(ui, &t);
                ui.add_space(space::M);
                let search = self.t("search-open");
                if widgets::nav_item(ui, &t, &search, Some(crate::icons::Icon::Search), false)
                    .on_hover_text("⌘K")
                    .clicked()
                {
                    self.search.show_window();
                }
                ui.add_space(space::S);
                ui.spacing_mut().item_spacing.y = space::XS;
                for section in Section::ALL {
                    let label = self.section_label(section);
                    if widgets::nav_item(
                        ui,
                        &t,
                        &label,
                        Some(section.icon()),
                        self.section == section,
                    )
                    .clicked()
                    {
                        self.section = section;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    let (key, kind) = views::model_tag(&self.state.model);
                    let label = self.t(key);
                    ui.add_space(space::XS);
                    widgets::tag(ui, &t, &label, kind);
                });
            });
    }

    /// Application icon and name at the top of the sidebar.
    fn brand(&self, ui: &mut Ui, t: &theme::Tokens) {
        let name = self.t("app-name");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S + 2.0;
            if let Some(icon) = &self.icon {
                ui.add(
                    egui::Image::new(icon)
                        .fit_to_exact_size(vec2(theme::ICON_SIZE, theme::ICON_SIZE))
                        .alt_text(name.clone()),
                );
            }
            ui.add(egui::Label::new(
                RichText::new(&name)
                    .font(FontId::new(size::BRAND, theme::serif()))
                    .color(t.ink),
            ));
        });
    }

    /// A new meeting alert becomes the notice line of the main window.
    fn show_meeting_alert(&mut self) {
        let Some((alert, at)) = self.state.meeting_alert else {
            return;
        };
        if self.seen_alert == Some(at) {
            return;
        }
        self.seen_alert = Some(at);
        let (_, key, count) = crate::format::meeting_alert_keys(alert);
        self.notice = Some(match count {
            Some(n) => self.t_args(key, &[("count", cv_i18n::Arg::Num(f64::from(n)))]),
            None => self.t(key),
        });
    }

    /// "A meeting is recording, quit?" (asked by the services when Quit is chosen).
    fn quit_confirmation(&mut self, ctx: &Context) {
        if !self.state.quit_confirm {
            return;
        }
        let t = theme::tokens(ctx);
        let (title, body, confirm, cancel) = (
            self.t("quit-confirm-title"),
            self.t("quit-confirm-body"),
            self.t("quit-confirm-yes"),
            self.t("common-cancel"),
        );
        let text = widgets::ConfirmText {
            title: &title,
            body: &body,
            confirm: &confirm,
            cancel: &cancel,
        };
        if let Some(quit) = widgets::confirm_modal(ctx, &t, egui::Id::unique("quit-confirm"), &text)
        {
            // Hidden at once; the services clear the request.
            self.state.quit_confirm = false;
            self.shared.state.update(|s| s.quit_confirm = false);
            self.send(Command::ConfirmQuit(quit));
        }
    }

    fn notice_banner(&mut self, ui: &mut Ui) {
        let Some(text) = self.notice.clone() else {
            return;
        };
        let t = theme::tokens(ui.ctx());
        ui.horizontal(|ui| {
            ui.label(widgets::error_text(&t, text));
            if ui
                .add(widgets::secondary_button(&t, &self.t("common-close")).small())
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
            Section::Files => views::files::show(ui, self),
            Section::History => views::history::show(ui, self),
            Section::Stats => views::stats::show(ui, self),
            Section::Vocabulary => views::vocabulary::show(ui, self),
            Section::Settings => views::settings::show(ui, self),
        }
    }
}

/// Whether eframe paints the main window this frame: not while it is minimized or covered
/// (on another desktop, under other windows). Unknown counts as painted, like eframe does.
///
/// The main window and the floating panel share one font texture. A frame of the main window
/// that is not painted keeps its texture changes waiting, while the panel, painted every
/// second, sends its own on top of them; when the main window had made the texture grow, the
/// panel wrote past the old size and the graphics library stopped the app (crash of
/// 16 December 2026). Drawing nothing then leaves no change waiting.
fn main_window_painted(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().visible()) != Some(false)
}

impl eframe::App for CraftApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.refresh(ctx);
        self.show_meeting_alert();
        crate::player::end_unseen(self);
        // The floating panel is drawn here, not in `ui`: eframe skips `ui` while the main
        // window is put away (invisible), but keeps calling `logic`.
        self.show_meeting_panel(ctx);
        self.save_notes(ctx);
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
            self.hide_main_window();
            if self.state.shortcut_capture == ShortcutCapture::Listening {
                self.send(Command::CancelShortcutCapture);
            }
        }
        if !main_window_painted(&ctx) {
            return;
        }
        self.quit_confirmation(&ctx);
        // Recording a shortcut only makes sense in Settings › Dictation (the tab itself cancels
        // when it is left); stop when another screen or the hidden window takes over.
        if self.state.shortcut_capture == ShortcutCapture::Listening
            && (self.section != Section::Settings || self.showing_onboarding())
        {
            self.send(Command::CancelShortcutCapture);
        }
        let t = theme::tokens(&ctx);
        if crate::panel::preview_enabled() {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(t.canvas))
                .show(ui, |ui| crate::panel::show_preview(ui, self));
            return;
        }
        let onboarding = self.showing_onboarding();
        if !onboarding {
            self.handle_shortcuts(&ctx);
            self.sidebar(ui);
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(t.canvas))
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
        crate::views::search::show(&ctx, self);
        widgets::window_drag_band(ui);
    }
}
