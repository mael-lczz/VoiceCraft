//! cv-ui: the VoiceCraft main window (eframe + egui, wgpu renderer, AccessKit).
#![forbid(unsafe_code)]

mod app;
mod panel;
mod player;
pub use eframe::egui;

pub mod format;
pub mod icons;
pub mod markdown;
mod notes;
pub mod selection;
mod snapshot;
pub mod theme;
mod views;
pub mod widgets;

pub use views::settings::ABOUT_PUBLIC_URL;

use std::sync::{Arc, OnceLock, RwLock};

use cv_domain::Settings;
use cv_domain::app::{CommandSender, SharedState};
use cv_i18n::{I18n, I18nError, Lang};

/// Everything the UI needs from the rest of the application.
#[derive(Debug, Clone)]
pub struct UiContext {
    pub storage: Arc<cv_storage::Storage>,
    pub paths: cv_storage::AppPaths,
    pub state: SharedState,
    pub commands: CommandSender,
    pub settings: Arc<RwLock<Settings>>,
    /// The UI stores its egui context here at startup so services can request repaints.
    pub egui_slot: Arc<OnceLock<egui::Context>>,
    /// Language used when the setting is `UiLanguage::System`.
    pub system_language: Lang,
    pub app_version: &'static str,
}

/// Errors that stop the window from running.
#[derive(Debug, thiserror::Error)]
pub enum UiError {
    #[error("cannot load the interface texts: {0}")]
    I18n(#[from] I18nError),
    #[error("window error: {0}")]
    Window(String),
}

/// Opens the main window and runs the event loop until the process ends.
///
/// Closing the window only hides it; quitting is the application's job (`Command::Quit`).
pub fn run(ctx: UiContext) -> Result<(), UiError> {
    let lang = app::resolve_language(ctx.settings_snapshot().ui_language, ctx.system_language);
    let title = I18n::new(lang)?.t("app-name");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title.clone())
            // A clear title bar over the content (sidebar and page run up to the top edge),
            // the window buttons kept; the title stays set for the Window menu and Mission
            // Control, and to find the window.
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_fullsize_content_view(true)
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([760.0, 520.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            // ⌘+ / ⌘− change the "Interface size" setting instead of a zoom that is not saved.
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            // A second `run` in the same process keeps the first context; nothing to do then.
            let _ = ctx.egui_slot.set(cc.egui_ctx.clone());
            let app = app::CraftApp::new(ctx)?;
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| UiError::Window(e.to_string()))
}

impl UiContext {
    pub(crate) fn settings_snapshot(&self) -> Settings {
        self.settings
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }
}
