//! Dictation: shortcut, microphone, behaviour, languages, speech engine.

use cv_domain::app::{Command, PrivacyPaneId, ShortcutCapture, ShortcutRejection};
use cv_domain::settings::{Hotkey, HotkeyMode, InputSensitivity};
use cv_transcription::registry::{EngineId, EngineRegistry, EngineRole};
use egui::{DragValue, RichText, Slider, Stroke, Ui};

use super::choices::toggle_language;
use super::{SettingsView, switch_hint, toggle};
use crate::app::CraftApp;
use crate::format::hotkey_keys;
use crate::theme::{self, Tokens, size, space};
use crate::views::model_status_text;
use crate::widgets;

/// Room kept for the percentage shown after the volume slider.
const VALUE_WIDTH: f32 = 48.0;

/// Changes made in the form during this frame.
#[derive(Default)]
struct Edits {
    hotkey: Option<Hotkey>,
    mode: Option<HotkeyMode>,
    microphone: Option<Option<String>>,
    sensitivity: Option<InputSensitivity>,
    minutes: Option<u32>,
}

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    save_captured_shortcut(app, view);
    let edits = form(ui, app, view);
    let volume = sounds(ui, app, t, &mut view.volume_edit);
    if edits.hotkey.is_some()
        || edits.mode.is_some()
        || edits.microphone.is_some()
        || edits.sensitivity.is_some()
        || edits.minutes.is_some()
        || volume.is_some()
    {
        app.edit_settings(|s| {
            let d = &mut s.dictation;
            if let Some(hotkey) = edits.hotkey {
                d.hotkey = hotkey;
            }
            if let Some(mode) = edits.mode {
                d.mode = mode;
            }
            if let Some(uid) = edits.microphone {
                d.microphone_uid = uid;
            }
            if let Some(sensitivity) = edits.sensitivity {
                d.sensitivity = sensitivity;
            }
            if let Some(minutes) = edits.minutes {
                d.max_duration_secs = minutes.saturating_mul(60);
            }
            if let Some(v) = volume {
                d.sound_volume = v;
            }
        });
    }
    behaviour(ui, app);
    widgets::section_header(ui, t, &app.t("settings-smart-dictation"));
    smart(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-dictation-languages"));
    languages(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-engine"));
    engine(ui, app, t);
}

/// Smarter dictation: numbers, AI clean-up with a style per kind of app, Enter, volume.
fn smart(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    use cv_domain::settings::{AppCategory, PressEnter, WritingStyle};
    let label = app.t("settings-numbers-to-digits");
    super::toggle(
        ui,
        app,
        &label,
        |s| s.dictation.numbers_to_digits,
        |s, v| {
            s.dictation.numbers_to_digits = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-numbers-to-digits-hint"));
    let label = app.t("settings-ai-cleanup");
    super::toggle(
        ui,
        app,
        &label,
        |s| s.dictation.ai_cleanup,
        |s, v| {
            s.dictation.ai_cleanup = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-ai-cleanup-hint"));
    if app.settings.dictation.ai_cleanup {
        ui.add_space(space::S);
        let provider = app.t(super::meetings::provider_name_key(app.settings.ai.provider));
        widgets::card_filled(ui, t, t.lilac, |ui| {
            ui.label(
                egui::RichText::new(app.t("settings-ai-cleanup-how-title"))
                    .family(crate::theme::semibold())
                    .color(t.ink),
            );
            ui.add_space(space::XS);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        app.t_args("settings-ai-cleanup-how", &[("provider", provider.into())]),
                    )
                    .color(t.ink),
                )
                .wrap(),
            );
        });
        ui.add_space(space::S);
        let styles = [
            (WritingStyle::Natural, app.t("settings-style-natural")),
            (WritingStyle::Formal, app.t("settings-style-formal")),
            (WritingStyle::Casual, app.t("settings-style-casual")),
        ];
        for category in AppCategory::ALL {
            let (name_key, apps_key) = match category {
                AppCategory::Email => ("settings-apps-email", "settings-apps-email-list"),
                AppCategory::Chat => ("settings-apps-chat", "settings-apps-chat-list"),
                AppCategory::Notes => ("settings-apps-notes", "settings-apps-notes-list"),
                AppCategory::Code => ("settings-apps-code", "settings-apps-code-list"),
                AppCategory::Other => ("settings-apps-other", "settings-apps-other-list"),
            };
            let (name, apps) = (app.t(name_key), app.t(apps_key));
            let current = app.settings.dictation.app_styles.get(category);
            let chosen = widgets::form_row(ui, t, &name, Some(&apps), |ui, _| {
                widgets::dropdown(ui, ("app-style", category as u8), &name, &current, &styles)
            });
            if let Some(style) = chosen {
                app.edit_settings(|s| s.dictation.app_styles.set(category, style));
            }
        }
    }
    ui.add_space(space::S);
    let enter_label = app.t("settings-press-enter");
    let enter_options = [
        (PressEnter::Never, app.t("settings-press-enter-never")),
        (PressEnter::ChatApps, app.t("settings-press-enter-chat")),
        (PressEnter::Always, app.t("settings-press-enter-always")),
    ];
    let current = app.settings.dictation.press_enter;
    let chosen = widgets::form_row(ui, t, &enter_label, None, |ui, _| {
        widgets::dropdown(ui, "press-enter", &enter_label, &current, &enter_options)
    });
    if let Some(choice) = chosen {
        app.edit_settings(|s| s.dictation.press_enter = choice);
    }
    ui.add_space(space::S);
    let label = app.t("settings-lower-volume");
    super::toggle(
        ui,
        app,
        &label,
        |s| s.dictation.lower_volume,
        |s, v| {
            s.dictation.lower_volume = v;
        },
    );
    super::switch_hint(ui, &app.t("settings-lower-volume-hint"));
}

/// Saves the combination the services captured, once per captured value, and sends the services
/// back to idle.
fn save_captured_shortcut(app: &mut CraftApp, view: &mut SettingsView) {
    match app.state.shortcut_capture {
        ShortcutCapture::Captured(hotkey) => {
            if view.last_saved_shortcut != Some(hotkey) {
                view.last_saved_shortcut = Some(hotkey);
                view.shortcut_saved = true;
                app.edit_settings(|s| s.dictation.hotkey = hotkey);
                app.send(Command::CancelShortcutCapture);
            }
        }
        ShortcutCapture::Idle => view.last_saved_shortcut = None,
        ShortcutCapture::Listening | ShortcutCapture::Rejected(_) => {
            view.shortcut_saved = false;
        }
    }
}

/// Message shown when a combination is refused.
fn rejection_key(reason: ShortcutRejection) -> &'static str {
    match reason {
        ShortcutRejection::NeedsModifier => "settings-shortcut-needs-modifier",
        ShortcutRejection::Reserved => "settings-shortcut-reserved",
        ShortcutRejection::NoAccessibility => "settings-shortcut-no-accessibility",
    }
}

/// The "Shortcut" row: current keys, change / reset buttons and the recording field.
/// Returns a shortcut to save (the reset button).
fn shortcut_row(
    ui: &mut Ui,
    app: &CraftApp,
    view: &mut SettingsView,
    t: &Tokens,
) -> Option<Hotkey> {
    let current = app.settings.dictation.hotkey;
    let capture = app.state.shortcut_capture;
    let label = app.t("settings-shortcut");
    let tip = app.t("settings-shortcut-tip");
    let mut reset = None;
    widgets::form_row(ui, t, &label, Some(&tip), |ui, _| {
        widgets::keycaps(
            ui,
            t,
            &hotkey_keys(&app.i18n, &current),
            widgets::KeycapSize::Small,
        );
        ui.add_space(space::XS);
        if capture == ShortcutCapture::Listening {
            listening_field(ui, app, t);
            if ui
                .add(widgets::secondary_button(t, &app.t("common-cancel")).small())
                .clicked()
            {
                app.send(Command::CancelShortcutCapture);
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let change = app.t("settings-shortcut-change");
            let text = if matches!(capture, ShortcutCapture::Rejected(_)) {
                app.t("common-retry")
            } else {
                change
            };
            if ui
                .add(widgets::secondary_button(t, &text).small())
                .clicked()
            {
                view.shortcut_saved = false;
                app.send(Command::StartShortcutCapture);
            }
            if current != Hotkey::default() {
                let label = app.t_args(
                    "settings-shortcut-reset",
                    &[(
                        "shortcut",
                        hotkey_keys(&app.i18n, &Hotkey::default()).join(" ").into(),
                    )],
                );
                if ui.add(widgets::ghost_button(t, &label).small()).clicked() {
                    reset = Some(Hotkey::default());
                }
            }
        });
        if let ShortcutCapture::Rejected(reason) = capture {
            ui.add(egui::Label::new(widgets::error_text(t, app.t(rejection_key(reason)))).wrap());
            if reason == ShortcutRejection::NoAccessibility
                && ui
                    .add(widgets::secondary_button(t, &app.t("permission-open-settings")).small())
                    .clicked()
            {
                app.send(Command::OpenPrivacyPane(PrivacyPaneId::Accessibility));
            }
        } else if view.shortcut_saved {
            ui.label(widgets::small_muted(t, app.t("settings-shortcut-saved")));
        }
    });
    reset
}

/// Highlighted field shown while waiting for the key combination: violet border, pulsing.
fn listening_field(ui: &mut Ui, app: &CraftApp, t: &Tokens) {
    let pulse = widgets::pulse_opacity(ui.input(|i| i.time));
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(60));
    egui::Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(
            theme::OUTLINE_WIDTH,
            Tokens::faded(t.violet, pulse),
        ))
        .corner_radius(theme::radius::CONTROL)
        .inner_margin(egui::Margin::symmetric(space::M as i8, space::S as i8))
        .show(ui, |ui| {
            // Same outer width as the drop-downs of the other rows.
            let inner = ui
                .available_width()
                .min(theme::CONTROL_WIDTH - 2.0 * space::M);
            ui.set_width(inner.max(0.0));
            ui.add(
                egui::Label::new(RichText::new(app.t("settings-shortcut-listening")).color(t.ink))
                    .wrap(),
            );
        });
    ui.add_space(space::XS);
}

fn form(ui: &mut Ui, app: &CraftApp, view: &mut SettingsView) -> Edits {
    let d = &app.settings.dictation;
    let mut edits = Edits::default();

    let modes = [
        (HotkeyMode::HoldOrTap, app.t("settings-mode-hold-or-tap")),
        (HotkeyMode::HoldOnly, app.t("settings-mode-hold-only")),
        (HotkeyMode::Toggle, app.t("settings-mode-toggle")),
    ];
    let mode_explanation = match d.mode {
        HotkeyMode::HoldOrTap => app.t("settings-mode-hold-or-tap-help"),
        HotkeyMode::HoldOnly => app.t("settings-mode-hold-only-help"),
        HotkeyMode::Toggle => app.t("settings-mode-toggle-help"),
    };
    let devices = view
        .devices
        .get_or_insert_with(cv_audio::capture::input_devices);
    let mut microphones: Vec<(Option<String>, String)> =
        vec![(None, app.t("settings-mic-default"))];
    microphones.extend(
        devices
            .iter()
            .map(|dev| (Some(dev.id.clone()), dev.name.clone())),
    );
    if let Some(uid) = &d.microphone_uid
        && !microphones.iter().any(|(id, _)| id.as_ref() == Some(uid))
    {
        microphones.push((Some(uid.clone()), app.t("settings-mic-missing")));
    }
    let sensitivities = [
        (
            InputSensitivity::Normal,
            app.t("settings-sensitivity-normal"),
        ),
        (InputSensitivity::Low, app.t("settings-sensitivity-low")),
        (InputSensitivity::Off, app.t("settings-sensitivity-off")),
    ];

    let minutes_value = (d.max_duration_secs / 60).clamp(1, 60);

    let t = theme::tokens(ui.ctx());
    let t = &t;

    edits.hotkey = shortcut_row(ui, app, view, t);

    let label = app.t("settings-mode");
    edits.mode = widgets::form_row(ui, t, &label, Some(&mode_explanation), |ui, _| {
        widgets::dropdown(ui, "settings-mode", &label, &d.mode, &modes)
    });

    let label = app.t("settings-microphone");
    edits.microphone = widgets::form_row(ui, t, &label, None, |ui, _| {
        widgets::dropdown(
            ui,
            "settings-microphone",
            &label,
            &d.microphone_uid,
            &microphones,
        )
    });

    let label = app.t("settings-sensitivity");
    edits.sensitivity = widgets::form_row(ui, t, &label, None, |ui, _| {
        widgets::dropdown(
            ui,
            "settings-sensitivity",
            &label,
            &d.sensitivity,
            &sensitivities,
        )
    });

    let minutes_edit = &mut view.minutes_edit;
    let label = app.t("settings-max-minutes");
    widgets::form_row(ui, t, &label, None, |ui, id| {
        let mut value = minutes_edit.unwrap_or(minutes_value);
        let response = ui
            .add(DragValue::new(&mut value).range(1..=60))
            .labelled_by(id);
        if response.changed() {
            *minutes_edit = Some(value);
        }
        if let Some(v) = *minutes_edit
            && !response.dragged()
            && !response.has_focus()
        {
            if v != minutes_value {
                edits.minutes = Some(v);
            }
            *minutes_edit = None;
        }
    });
    edits
}

/// Sounds checkbox and volume slider; returns a volume to save.
fn sounds(
    ui: &mut Ui,
    app: &mut CraftApp,
    t: &Tokens,
    volume_edit: &mut Option<f32>,
) -> Option<f32> {
    let enabled = app.settings.dictation.sounds_enabled;
    let stored = app.settings.dictation.sound_volume;
    let label = app.t("settings-sounds");
    ui.add_space(space::M);
    toggle(
        ui,
        app,
        &label,
        |s| s.dictation.sounds_enabled,
        |s, v| {
            s.dictation.sounds_enabled = v;
        },
    );
    let mut percent = volume_edit.unwrap_or(stored) * 100.0;
    let volume_label = app.t("settings-volume");
    let response = widgets::form_row(ui, t, &volume_label, None, |ui, id| {
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                // Leave room for the percentage after the slider.
                let slider_width = (ui.spacing().slider_width - VALUE_WIDTH).max(0.0);
                ui.spacing_mut().slider_width = slider_width;
                let response = ui
                    .add(
                        Slider::new(&mut percent, 0.0..=100.0)
                            .integer()
                            .show_value(false),
                    )
                    .labelled_by(id);
                ui.label(app.t_args(
                    "settings-volume-value",
                    &[("percent", (percent.round() as i64).into())],
                ));
                response
            })
            .inner
        })
        .inner
    });
    if response.changed() {
        *volume_edit = Some((percent / 100.0).clamp(0.0, 1.0));
    }
    let mut commit = None;
    if let Some(v) = *volume_edit
        && !response.dragged()
        && !response.has_focus()
    {
        if (v - stored).abs() > f32::EPSILON {
            commit = Some(v);
        }
        *volume_edit = None;
    }
    commit
}

fn behaviour(ui: &mut Ui, app: &mut CraftApp) {
    let label = app.t("settings-add-space");
    toggle(
        ui,
        app,
        &label,
        |s| s.dictation.add_space_after_paste,
        |s, v| {
            s.dictation.add_space_after_paste = v;
        },
    );
    let label = app.t("settings-copy-only");
    toggle(
        ui,
        app,
        &label,
        |s| s.dictation.copy_only,
        |s, v| {
            s.dictation.copy_only = v;
        },
    );
    let label = app.t("settings-light-cleanup");
    toggle(
        ui,
        app,
        &label,
        |s| s.dictation.light_cleanup,
        |s, v| {
            s.dictation.light_cleanup = v;
        },
    );
    let label = app.t("settings-voice-commands");
    toggle(
        ui,
        app,
        &label,
        |s| s.dictation.voice_commands,
        |s, v| {
            s.dictation.voice_commands = v;
        },
    );
    let label = app.t("settings-show-pill");
    toggle(
        ui,
        app,
        &label,
        |s| s.dictation.show_resting_pill,
        |s, v| {
            s.dictation.show_resting_pill = v;
        },
    );
    switch_hint(ui, &app.t("settings-show-pill-hint"));
}

fn languages(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    ui.label(widgets::muted(
        t,
        app.t("settings-dictation-languages-help"),
    ));
    let selected = app.settings.dictation.dictation_languages.clone();
    for (code, key) in [("fr", "lang-name-fr"), ("en", "lang-name-en")] {
        let mut on = selected.iter().any(|c| c == code);
        // The last remaining language cannot be unchecked.
        let locked = on && selected.len() <= 1;
        let label = app.t(key);
        let changed = ui
            .add_enabled_ui(!locked, |ui| {
                widgets::switch(ui, t, &mut on, &label).changed()
            })
            .inner;
        ui.add_space(space::XS);
        if changed {
            app.edit_settings(|s| {
                toggle_language(&mut s.dictation.dictation_languages, code, on);
            });
        }
    }
}

fn engine(ui: &mut Ui, app: &CraftApp, t: &Tokens) {
    let registry = EngineRegistry::new();
    let has_primary = registry
        .engines()
        .iter()
        .any(|e| e.role == EngineRole::Primary && e.id == EngineId::ParakeetUltra);
    widgets::card(ui, t, |ui| {
        if has_primary {
            ui.label(
                RichText::new(app.t("settings-engine-parakeet"))
                    .size(size::HEADING)
                    .family(theme::semibold())
                    .color(t.ink),
            );
        }
        ui.label(model_status_text(app, &app.state.model));
        ui.label(widgets::muted(t, app.t("settings-engine-permanent")));
        ui.add_space(space::S);
        for (id, key) in [
            (EngineId::WhisperLargeV3Turbo, "settings-engine-whisper"),
            (EngineId::AppleSpeech, "settings-engine-apple-speech"),
        ] {
            // Only engines the registry does not offer yet are listed as "later".
            let available = registry.engines().iter().any(|e| e.id == id);
            if !available {
                ui.label(widgets::muted(
                    t,
                    app.t_args("settings-engine-later", &[("name", app.t(key).into())]),
                ));
            }
        }
    });
}
