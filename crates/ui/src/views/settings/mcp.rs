//! Settings › MCP: lets AI apps (Claude, ChatGPT, editors…) read VoiceCraft through the Model
//! Context Protocol (`voicecraft --mcp`, read only), off by default; adds VoiceCraft to the
//! Claude app on request, or gives the command and configuration for other apps.

use std::path::{Path, PathBuf};

use egui::Ui;
use serde_json::{Map, Value, json};

use super::{switch_hint, toggle};
use crate::app::CraftApp;
use crate::format::format_local;
use crate::theme::{Tokens, space};
use crate::widgets;

/// Name of VoiceCraft in the apps' MCP configuration.
const SERVER_NAME: &str = "voicecraft";
/// "Copied" feedback ids.
const COPY_COMMAND: i64 = -910;
const COPY_CONFIG: i64 = -911;

pub fn show(ui: &mut Ui, app: &mut CraftApp, t: &Tokens) {
    ui.label(widgets::muted(t, app.t("mcp-intro")));
    ui.add_space(space::S);
    let label = app.t("mcp-enabled");
    toggle(ui, app, &label, |s| s.mcp.enabled, |s, v| s.mcp.enabled = v);
    switch_hint(ui, &app.t("mcp-enabled-hint"));
    if app.settings.mcp.enabled {
        let label = app.t("mcp-share-dictations");
        toggle(
            ui,
            app,
            &label,
            |s| s.mcp.share_dictations,
            |s, v| s.mcp.share_dictations = v,
        );
        switch_hint(ui, &app.t("mcp-share-dictations-hint"));
    }
    ui.add_space(space::XS);
    ui.label(widgets::small_muted(t, last_access(app)));

    widgets::section_header(ui, t, &app.t("mcp-connect"));
    let Some(program) = program() else {
        ui.label(widgets::error_text(t, app.t("common-error-generic")));
        return;
    };
    claude_app(ui, app, t, &program);
    ui.add_space(space::M);
    other_apps(ui, app, t, &program);
}

/// The VoiceCraft program the AI apps start (the one running now).
fn program() -> Option<String> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(str::to_owned))
}

fn last_access(app: &CraftApp) -> String {
    let note = std::fs::read(app.shared.paths.mcp_access())
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let at = note.as_ref().and_then(|n| n["at_ms"].as_i64());
    match at {
        Some(ms) => app.t_args(
            "mcp-last-access",
            &[("date", format_local(ms, &app.t("datetime-format")).into())],
        ),
        None => app.t("mcp-never-accessed"),
    }
}

/// The Claude app's configuration file.
fn claude_config() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Claude/claude_desktop_config.json"))
}

fn claude_app(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, program: &str) {
    let Some(config) = claude_config() else {
        return;
    };
    let installed = config.parent().is_some_and(Path::is_dir);
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    let added = has_server(&text);
    widgets::card(ui, t, |ui| {
        ui.label(egui::RichText::new(app.t("mcp-claude-title")).family(crate::theme::semibold()));
        ui.add_space(space::XS);
        let state = if !installed {
            "mcp-claude-missing"
        } else if added {
            "mcp-claude-added"
        } else {
            "mcp-claude-not-added"
        };
        ui.label(widgets::small_muted(t, app.t(state)));
        if !installed {
            return;
        }
        ui.add_space(space::S);
        let (button, result) = if added {
            ("mcp-claude-remove", without_server(&text))
        } else {
            ("mcp-claude-add", with_server(&text, program))
        };
        if ui
            .add(widgets::secondary_button(t, &app.t(button)))
            .clicked()
        {
            app.notice = Some(
                match result.and_then(|new| write_with_backup(&config, &new)) {
                    Ok(()) => app.t(if added {
                        "mcp-claude-removed"
                    } else {
                        "mcp-claude-done"
                    }),
                    Err(_) => app.t("mcp-claude-failed"),
                },
            );
        }
    });
}

fn other_apps(ui: &mut Ui, app: &mut CraftApp, t: &Tokens, program: &str) {
    widgets::card(ui, t, |ui| {
        ui.label(egui::RichText::new(app.t("mcp-other-title")).family(crate::theme::semibold()));
        ui.add_space(space::XS);
        ui.label(widgets::small_muted(t, app.t("mcp-other-help")));
        ui.add_space(space::S);
        ui.horizontal_wrapped(|ui| {
            let label = if app.is_copied(ui.ctx(), COPY_COMMAND) {
                app.t("common-copied")
            } else {
                app.t("mcp-copy-command")
            };
            if ui
                .add(widgets::secondary_button(t, &label).icon(crate::icons::Icon::Copy))
                .clicked()
            {
                let text = format!("claude mcp add {SERVER_NAME} -- \"{program}\" --mcp");
                app.copy_text(ui.ctx(), COPY_COMMAND, &text);
            }
            let label = if app.is_copied(ui.ctx(), COPY_CONFIG) {
                app.t("common-copied")
            } else {
                app.t("mcp-copy-config")
            };
            if ui
                .add(widgets::secondary_button(t, &label).icon(crate::icons::Icon::Copy))
                .clicked()
            {
                let text = with_server("", program).unwrap_or_default();
                app.copy_text(ui.ctx(), COPY_CONFIG, &text);
            }
        });
    });
}

/// The JSON object of a configuration file ("" = a new, empty one).
fn parse(config: &str) -> Result<Map<String, Value>, String> {
    if config.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(config) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err("not a JSON object".into()),
    }
}

fn pretty(map: Map<String, Value>) -> Result<String, String> {
    serde_json::to_string_pretty(&Value::Object(map))
        .map(|s| s + "\n")
        .map_err(|e| e.to_string())
}

/// Whether the configuration starts VoiceCraft.
pub(crate) fn has_server(config: &str) -> bool {
    parse(config).is_ok_and(|m| {
        m.get("mcpServers")
            .and_then(|s| s.get(SERVER_NAME))
            .is_some()
    })
}

/// The configuration with VoiceCraft added (other servers and settings kept).
pub(crate) fn with_server(config: &str, program: &str) -> Result<String, String> {
    let mut map = parse(config)?;
    let servers = map
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(servers) = servers else {
        return Err("mcpServers is not an object".into());
    };
    servers.insert(
        SERVER_NAME.into(),
        json!({ "command": program, "args": ["--mcp"] }),
    );
    pretty(map)
}

/// The configuration without VoiceCraft.
pub(crate) fn without_server(config: &str) -> Result<String, String> {
    let mut map = parse(config)?;
    if let Some(Value::Object(servers)) = map.get_mut("mcpServers") {
        servers.remove(SERVER_NAME);
    }
    pretty(map)
}

/// Writes `text` to `path`, after copying the current file next to it (`.voicecraft-backup`).
fn write_with_backup(path: &Path, text: &str) -> Result<(), String> {
    if path.is_file() {
        let backup = path.with_extension("json.voicecraft-backup");
        std::fs::copy(path, backup).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.voicecraft-tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = "/Applications/VoiceCraft.app/Contents/MacOS/voicecraft";

    #[test]
    fn adds_and_removes_voicecraft_and_keeps_the_rest() {
        let original = r#"{"mcpServers":{"other":{"command":"x"}},"globalShortcut":"Cmd+K"}"#;
        assert!(!has_server(original));
        let added = with_server(original, PROGRAM).expect("add");
        assert!(has_server(&added));
        let v: Value = serde_json::from_str(&added).expect("json");
        assert_eq!(v["mcpServers"]["voicecraft"]["command"], PROGRAM);
        assert_eq!(v["mcpServers"]["voicecraft"]["args"][0], "--mcp");
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["globalShortcut"], "Cmd+K");
        // Adding twice changes nothing.
        assert_eq!(with_server(&added, PROGRAM).expect("again"), added);
        let removed = without_server(&added).expect("remove");
        assert!(!has_server(&removed));
        let v: Value = serde_json::from_str(&removed).expect("json");
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
    }

    #[test]
    fn a_missing_file_gets_a_new_configuration_and_a_broken_one_is_not_touched() {
        let fresh = with_server("", PROGRAM).expect("new");
        assert!(has_server(&fresh));
        assert!(with_server("{ broken", PROGRAM).is_err());
        assert!(with_server("[1, 2]", PROGRAM).is_err());
        assert!(with_server(r#"{"mcpServers": 3}"#, PROGRAM).is_err());
        assert!(without_server("{ broken").is_err());
    }

    #[test]
    fn writing_keeps_a_copy_of_the_previous_file() {
        let tmp = tempfile::tempdir().expect("tmp");
        let path = tmp.path().join("claude_desktop_config.json");
        std::fs::write(&path, "{}").expect("write");
        write_with_backup(&path, "{\"a\":1}").expect("write");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "{\"a\":1}");
        let backup = tmp
            .path()
            .join("claude_desktop_config.json.voicecraft-backup");
        assert_eq!(std::fs::read_to_string(backup).expect("backup"), "{}");
    }
}
