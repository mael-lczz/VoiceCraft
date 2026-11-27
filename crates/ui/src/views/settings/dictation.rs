//! Dictation: shortcut, microphone, behaviour, languages, speech engine.

use cv_domain::settings::{Hotkey, HotkeyMode, InputSensitivity};
use cv_transcription::registry::{EngineId, EngineRegistry, EngineRole};
use egui::{DragValue, Grid, RichText, Slider, Ui};

use super::choices::{ShortcutPreset, toggle_language};
use super::{SettingsView, toggle};
use crate::app::CraftApp;
use crate::format::format_hotkey;
use crate::theme::{self, Tokens, size, space};
use crate::views::model_status_text;
use crate::widgets;

/// Value of the shortcut dropdown: a preset, or the current custom shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShortcutChoice {
    Preset(ShortcutPreset),
    Custom,
}

/// Changes made in the form during this frame.
#[derive(Default)]
struct Edits {
    hotkey: Option<Hotkey>,
    mode: Option<HotkeyMode>,
    microphone: Option<Option<String>>,
    sensitivity: Option<InputSensitivity>,
    minutes: Option<u32>,
}

fn preset_label(app: &CraftApp, preset: ShortcutPreset) -> String {
    match preset {
        ShortcutPreset::RightOption => app.t("settings-shortcut-right-option"),
        ShortcutPreset::Function => app.t("settings-shortcut-fn"),
        other => format_hotkey(&other.hotkey()),
    }
}

pub fn show(ui: &mut Ui, app: &mut CraftApp, view: &mut SettingsView, t: &Tokens) {
    let edits = form(ui, app, view);
    let volume = sounds(ui, app, &mut view.volume_edit);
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
    ui.add_space(space::S);
    behaviour(ui, app);
    widgets::section_header(ui, t, &app.t("settings-dictation-languages"));
    languages(ui, app, t);
    widgets::section_header(ui, t, &app.t("settings-engine"));
    engine(ui, app, t);
}

fn form(ui: &mut Ui, app: &CraftApp, view: &mut SettingsView) -> Edits {
    let d = &app.settings.dictation;
    let mut edits = Edits::default();

    let current_choice = ShortcutPreset::from_hotkey(&d.hotkey)
        .map_or(ShortcutChoice::Custom, ShortcutChoice::Preset);
    let mut shortcuts: Vec<(ShortcutChoice, String)> = ShortcutPreset::ALL
        .iter()
        .map(|p| (ShortcutChoice::Preset(*p), preset_label(app, *p)))
        .collect();
    if current_choice == ShortcutChoice::Custom {
        shortcuts.push((
            ShortcutChoice::Custom,
            app.t_args(
                "settings-shortcut-custom",
                &[("shortcut", format_hotkey(&d.hotkey).into())],
            ),
        ));
    }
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
    let minutes_edit = &mut view.minutes_edit;
    Grid::new("settings-dictation-grid")
        .num_columns(2)
        .spacing([space::L, space::S])
        .show(ui, |ui| {
            let label = app.t("settings-shortcut");
            if let Some(ShortcutChoice::Preset(p)) = widgets::form_row(ui, &label, |ui, _| {
                widgets::dropdown(ui, "settings-shortcut", &label, &current_choice, &shortcuts)
            }) {
                edits.hotkey = Some(p.hotkey());
            }

            let label = app.t("settings-mode");
            ui.label(&label);
            ui.vertical(|ui| {
                if let Some(mode) = widgets::dropdown(ui, "settings-mode", &label, &d.mode, &modes)
                {
                    edits.mode = Some(mode);
                }
                ui.label(widgets::small_muted(
                    &theme::tokens(ui.ctx()),
                    &mode_explanation,
                ));
            });
            ui.end_row();

            let label = app.t("settings-microphone");
            edits.microphone = widgets::form_row(ui, &label, |ui, _| {
                widgets::dropdown(
                    ui,
                    "settings-microphone",
                    &label,
                    &d.microphone_uid,
                    &microphones,
                )
            });

            let label = app.t("settings-sensitivity");
            edits.sensitivity = widgets::form_row(ui, &label, |ui, _| {
                widgets::dropdown(
                    ui,
                    "settings-sensitivity",
                    &label,
                    &d.sensitivity,
                    &sensitivities,
                )
            });

            let label = app.t("settings-max-minutes");
            widgets::form_row(ui, &label, |ui, id| {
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
        });
    edits
}

/// Sounds checkbox and volume slider; returns a volume to save.
fn sounds(ui: &mut Ui, app: &mut CraftApp, volume_edit: &mut Option<f32>) -> Option<f32> {
    let enabled = app.settings.dictation.sounds_enabled;
    let stored = app.settings.dictation.sound_volume;
    let label = app.t("settings-sounds");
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
    let response = ui.add_enabled(
        enabled,
        Slider::new(&mut percent, 0.0..=100.0)
            .integer()
            .text(app.t("settings-volume")),
    );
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
            .add_enabled(!locked, egui::Checkbox::new(&mut on, label))
            .changed();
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
                    .color(t.text),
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
