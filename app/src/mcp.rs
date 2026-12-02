//! `voicecraft --mcp`: a Model Context Protocol server on stdin/stdout, so that AI apps
//! (Claude, ChatGPT, editors…) can read the user's meetings and, if allowed, dictations.
//!
//! Read only: the database is opened in query-only mode and nothing is ever written, except a
//! small "last access" note shown in Settings › MCP. Every call checks the settings again, so
//! turning the access off in VoiceCraft takes effect at once. Chats with the AI and audio are
//! never shared. Messages are JSON-RPC 2.0, one per line; nothing else goes to stdout.

use std::io::{BufRead, Write};

use cv_domain::{HistoryId, MeetingId, Settings};
use cv_i18n::{Arg, I18n, Lang};
use cv_storage::{AppPaths, HitKind, SegmentSource, Storage, peek_settings};
use serde_json::{Value, json};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Protocol revisions understood (the tools part is the same in all of them), newest first.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// Longest text returned by one call; the rest is cut with a note (AI apps have limits).
const MAX_CHARS: usize = 120_000;

/// Runs the server until stdin closes.
pub fn run() -> anyhow::Result<()> {
    let paths = AppPaths::default_root()?;
    let server = Server::new(paths);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = server.handle_line(&line) {
            writeln!(stdout, "{answer}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// The server state: where the data is.
pub struct Server {
    paths: AppPaths,
}

impl Server {
    pub fn new(paths: AppPaths) -> Self {
        Self { paths }
    }

    /// Answers one line (a message or a batch); `None` for notifications.
    pub fn handle_line(&self, line: &str) -> Option<String> {
        let message: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => return Some(error(Value::Null, -32700, "Parse error").to_string()),
        };
        let answer = match message {
            Value::Array(batch) => {
                let answers: Vec<Value> = batch.iter().filter_map(|m| self.handle(m)).collect();
                (!answers.is_empty()).then_some(Value::Array(answers))
            }
            single => self.handle(&single),
        };
        answer.map(|a| a.to_string())
    }

    fn handle(&self, message: &Value) -> Option<Value> {
        let id = message.get("id").cloned();
        let method = message.get("method").and_then(Value::as_str);
        let (Some(id), Some(method)) = (id, method) else {
            // A notification (no id) or an answer from the client: nothing to say.
            return None;
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => self.call(&params),
            _ => Err((-32601, format!("Method not found: {method}"))),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err((code, text)) => error(id, code, &text),
        })
    }

    fn call(&self, params: &Value) -> Result<Value, (i64, String)> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or((-32602, "Missing tool name".to_owned()))?;
        if !tools().iter().any(|t| t["name"] == name) {
            return Err((-32602, format!("Unknown tool: {name}")));
        }
        let args = params.get("arguments").cloned().unwrap_or(Value::Null);
        let settings = peek_settings(&self.paths);
        let text =
            if settings.mcp.enabled {
                self.note_access(name);
                Reader::open(&self.paths, &settings).and_then(|r| r.run(name, &args))
            } else {
                Err("VoiceCraft does not share anything with AI apps right now. The user can allow \
                 it in VoiceCraft › Settings › MCP."
                .to_owned())
            };
        Ok(match text {
            Ok(text) => {
                json!({ "content": [{ "type": "text", "text": cut(text) }], "isError": false })
            }
            Err(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
        })
    }

    /// Writes when and which tool was used last (shown in Settings › MCP); never the request.
    fn note_access(&self, tool: &str) {
        let note = json!({ "at_ms": now_ms(), "tool": tool });
        let path = access_file(&self.paths);
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, note.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
        cv_storage::diagnostic::init(&self.paths);
        cv_storage::diagnostic::log("mcp", &format!("{tool} used by an AI app"));
    }
}

fn access_file(paths: &AppPaths) -> std::path::PathBuf {
    paths.mcp_access()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|v| PROTOCOLS.contains(v))
        .unwrap_or(PROTOCOLS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "voicecraft", "title": "VoiceCraft", "version": VERSION },
        "instructions": "VoiceCraft holds the user's meeting and lecture notes (titles, AI \
            summaries, the user's own notes, timestamped transcripts) and, when allowed, their \
            dictation history. Use search or list_meetings first, then get_meeting with an id. \
            Read only.",
    })
}

fn tools() -> Vec<Value> {
    let read_only = json!({ "readOnlyHint": true, "openWorldHint": false });
    vec![
        json!({
            "name": "list_meetings",
            "title": "List meetings",
            "description": "Lists the user's meetings and lectures, newest first: id, title, date, \
                length and whether a summary exists. Optional search in titles, summaries and \
                transcripts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words to look for (optional)." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Default 20." },
                },
            },
            "annotations": read_only,
        }),
        json!({
            "name": "get_meeting",
            "title": "Read a meeting",
            "description": "Returns one meeting as Markdown: title, date, summary, the user's \
                notes and the transcript with speakers and times.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "Meeting id from list_meetings or search." },
                    "part": {
                        "type": "string",
                        "enum": ["all", "summary", "notes", "transcript"],
                        "description": "What to return (default all).",
                    },
                },
                "required": ["id"],
            },
            "annotations": read_only,
        }),
        json!({
            "name": "search",
            "title": "Search VoiceCraft",
            "description": "Searches meeting titles, summaries, notes and transcripts (and \
                dictations when the user allows it). Returns short excerpts with ids.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "At least 2 characters." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Default 20." },
                },
                "required": ["query"],
            },
            "annotations": read_only,
        }),
        json!({
            "name": "list_dictations",
            "title": "List dictations",
            "description": "Lists the user's recent dictations (text and date), newest first, \
                when the user allows it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words to look for (optional)." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Default 20." },
                },
            },
            "annotations": read_only,
        }),
    ]
}

fn cut(text: String) -> String {
    if text.chars().count() <= MAX_CHARS {
        return text;
    }
    let mut out: String = text.chars().take(MAX_CHARS).collect();
    out.push_str("\n\n[… cut: the text is too long. Ask for one part with get_meeting `part`.]");
    out
}

/// One call's view of the data.
struct Reader<'a> {
    storage: Storage,
    settings: &'a Settings,
    i18n: I18n,
}

impl<'a> Reader<'a> {
    fn open(paths: &AppPaths, settings: &'a Settings) -> Result<Self, String> {
        let storage = Storage::open_query_only(paths)
            .map_err(|_| "VoiceCraft's data cannot be read (no data yet, or another version).")?;
        let system = Lang::from_locale(&cv_platform_macos::shell::preferred_language());
        let lang = crate::core::ui_lang(settings, system);
        let i18n = I18n::new(lang).map_err(|_| "Interface texts missing.")?;
        Ok(Self {
            storage,
            settings,
            i18n,
        })
    }

    fn run(&self, tool: &str, args: &Value) -> Result<String, String> {
        let limit = |default: u64, max: u64| {
            args.get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(default)
                .clamp(1, max) as usize
        };
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|q| !q.is_empty());
        match tool {
            "list_meetings" => self.list_meetings(query, limit(20, 100)),
            "get_meeting" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_i64)
                    .ok_or("Give the meeting `id`.")?;
                let part = args.get("part").and_then(Value::as_str).unwrap_or("all");
                self.get_meeting(MeetingId(id), part)
            }
            "search" => self.search(query.ok_or("Give a `query`.")?, limit(20, 50)),
            "list_dictations" => self.list_dictations(query, limit(20, 100)),
            _ => Err("Unknown tool.".into()),
        }
    }

    fn date(&self, ms: i64) -> String {
        cv_ui::format::format_local(ms, &self.i18n.t("datetime-format"))
    }

    fn list_meetings(&self, query: Option<&str>, limit: usize) -> Result<String, String> {
        let meetings = self
            .storage
            .list_meetings(query, limit, 0)
            .map_err(|_| "Meetings cannot be read.")?;
        if meetings.is_empty() {
            return Ok("No meeting found.".into());
        }
        Ok(meetings
            .iter()
            .map(|m| {
                let minutes = m
                    .ended_at_ms
                    .map(|end| format!(", {} min", (end - m.started_at_ms).max(0) / 60_000))
                    .unwrap_or_default();
                let summary = if m.summary.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                    ", summary"
                } else {
                    ""
                };
                format!(
                    "- id {}: {} ({}{minutes}{summary})",
                    m.id.0,
                    m.title.trim(),
                    self.date(m.started_at_ms)
                )
            })
            .collect::<Vec<_>>()
            .join("\n"))
    }

    fn get_meeting(&self, id: MeetingId, part: &str) -> Result<String, String> {
        let m = self
            .storage
            .get_meeting(id)
            .map_err(|_| format!("No meeting with id {}.", id.0))?;
        let all = part == "all";
        let mut out = format!("# {}\n\n{}\n", m.title.trim(), self.date(m.started_at_ms));
        if all || part == "summary" {
            out.push_str("\n## Summary\n\n");
            out.push_str(m.summary.as_deref().map_or("(no summary)", str::trim));
            out.push('\n');
        }
        if all || part == "notes" {
            let notes = m.my_notes.trim();
            if !notes.is_empty() || !all {
                out.push_str("\n## Notes\n\n");
                out.push_str(if notes.is_empty() {
                    "(no notes)"
                } else {
                    notes
                });
                out.push('\n');
            }
        }
        if all || part == "transcript" {
            out.push_str("\n## Transcript\n\n");
            out.push_str(&self.transcript(id));
        }
        Ok(out)
    }

    fn transcript(&self, id: MeetingId) -> String {
        let segments = self.storage.list_segments(id).unwrap_or_default();
        if segments.is_empty() {
            return "(empty)\n".into();
        }
        let names = self.storage.speaker_names(id).unwrap_or_default();
        let person = |n: u32| {
            self.i18n.t_args(
                "meeting-speaker-person",
                &[("number", Arg::Num(f64::from(n)))],
            )
        };
        let people = cv_ui::format::speaker_labels(&segments, &names, person);
        let me = self
            .settings
            .user_name()
            .map_or_else(|| self.i18n.t("meeting-speaker-me"), str::to_owned);
        let mut out = String::new();
        for s in segments {
            let who = match (s.source, s.speaker.and_then(|n| people.get(n as usize))) {
                (SegmentSource::Me, _) => me.clone(),
                (_, Some(label)) => label.clone(),
                (SegmentSource::Them, None) => self.i18n.t("meeting-speaker-them"),
                (SegmentSource::File, None) => self.i18n.t("meeting-speaker-file"),
            };
            let secs = s.start_ms.max(0) / 1000;
            out.push_str(&format!(
                "[{:02}:{:02}] {who}: {}\n",
                secs / 60,
                secs % 60,
                s.text.trim()
            ));
        }
        out
    }

    fn search(&self, query: &str, limit: usize) -> Result<String, String> {
        if query.chars().count() < 2 {
            return Err("The query needs at least 2 characters.".into());
        }
        let hits = self
            .storage
            .search_all(query, 200)
            .map_err(|_| "The search failed.")?;
        let dictations = self.settings.mcp.share_dictations;
        let lines: Vec<String> = hits
            .into_iter()
            .filter_map(|h| {
                let (what, id) = match h.kind {
                    HitKind::Dictation(HistoryId(id)) if dictations => ("dictation", id),
                    HitKind::MeetingTitle(MeetingId(id)) => ("meeting title", id),
                    HitKind::MeetingSummary(MeetingId(id)) => ("meeting summary", id),
                    HitKind::MeetingNotes(MeetingId(id)) => ("meeting notes", id),
                    HitKind::MeetingTranscript(MeetingId(id)) => ("meeting transcript", id),
                    // Chats with the AI and refused dictations are never shared.
                    _ => return None,
                };
                Some(format!(
                    "- {what} (id {id}, {}): {}: {}",
                    self.date(h.at_ms),
                    h.title.trim(),
                    h.snippet.trim()
                ))
            })
            .take(limit)
            .collect();
        Ok(if lines.is_empty() {
            "Nothing found.".into()
        } else {
            lines.join("\n")
        })
    }

    fn list_dictations(&self, query: Option<&str>, limit: usize) -> Result<String, String> {
        if !self.settings.mcp.share_dictations {
            return Err("The user does not share dictations (VoiceCraft › Settings › MCP).".into());
        }
        let entries = self
            .storage
            .list_history(query, limit, 0)
            .map_err(|_| "Dictations cannot be read.")?;
        if entries.is_empty() {
            return Ok("No dictation found.".into());
        }
        Ok(entries
            .iter()
            .map(|e| format!("- {}: {}", self.date(e.created_at_ms), e.text.trim()))
            .collect::<Vec<_>>()
            .join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_storage::{NewHistoryEntry, NewMeeting, NewSegment, save_settings};

    fn setup(enabled: bool, dictations: bool) -> (tempfile::TempDir, Server) {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        let storage = Storage::open(&paths).expect("db");
        let id = storage
            .create_meeting(NewMeeting {
                title: "Cours de chimie".into(),
                started_at_ms: 1_000_000,
            })
            .expect("meeting");
        storage
            .add_segment(NewSegment {
                meeting_id: id,
                source: SegmentSource::Them,
                start_ms: 65_000,
                end_ms: 70_000,
                text: "La liaison covalente partage deux électrons.".into(),
                speaker: Some(0),
            })
            .expect("line");
        storage
            .set_summary(id, "Les liaisons chimiques.", None, None)
            .expect("summary");
        storage
            .add_history(NewHistoryEntry {
                created_at_ms: 2_000_000,
                text: "Penser à réviser la covalente".into(),
                raw_text: String::new(),
                engine: "p".into(),
                language: None,
                duration_ms: 1000,
                target_app: None,
                pasted: true,
                audio_path: None,
            })
            .expect("dictation");
        let mut settings = Settings::default();
        settings.mcp.enabled = enabled;
        settings.mcp.share_dictations = dictations;
        settings.ui_language = cv_domain::UiLanguage::Fr;
        save_settings(&paths, &settings).expect("settings");
        (tmp, Server::new(paths))
    }

    fn ask(server: &Server, message: Value) -> Value {
        let answer = server.handle_line(&message.to_string()).expect("answer");
        assert!(!answer.contains('\n'), "one message per line");
        serde_json::from_str(&answer).expect("json")
    }

    fn call(server: &Server, name: &str, arguments: Value) -> (bool, String) {
        let a = ask(
            server,
            json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":name,"arguments":arguments}}),
        );
        let r = &a["result"];
        (
            r["isError"].as_bool().expect("isError"),
            r["content"][0]["text"].as_str().expect("text").to_owned(),
        )
    }

    #[test]
    fn handshake_and_tool_list() {
        let (_t, server) = setup(true, false);
        let a = ask(
            &server,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}),
        );
        assert_eq!(a["id"], 1);
        assert_eq!(a["result"]["protocolVersion"], "2025-06-18");
        assert!(a["result"]["capabilities"]["tools"].is_object());
        let old = ask(
            &server,
            json!({"jsonrpc":"2.0","id":"x","method":"initialize","params":{"protocolVersion":"1999-01-01"}}),
        );
        assert_eq!(old["result"]["protocolVersion"], PROTOCOLS[0]);
        assert_eq!(
            server.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            None
        );
        let tools = ask(
            &server,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        );
        let names: Vec<&str> = tools["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .map(|t| t["name"].as_str().expect("name"))
            .collect();
        assert_eq!(
            names,
            ["list_meetings", "get_meeting", "search", "list_dictations"]
        );
        let ping = ask(&server, json!({"jsonrpc":"2.0","id":3,"method":"ping"}));
        assert_eq!(ping["result"], json!({}));
        let unknown = ask(&server, json!({"jsonrpc":"2.0","id":4,"method":"nope"}));
        assert_eq!(unknown["error"]["code"], -32601);
        let bad = ask(
            &server,
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"delete_everything"}}),
        );
        assert_eq!(bad["error"]["code"], -32602);
        let parse: Value =
            serde_json::from_str(&server.handle_line("{oops").expect("answer")).expect("json");
        assert_eq!(parse["error"]["code"], -32700);
    }

    #[test]
    fn nothing_is_shared_while_access_is_off() {
        let (tmp, server) = setup(false, true);
        for (tool, args) in [
            ("list_meetings", json!({})),
            ("get_meeting", json!({"id": 1})),
            ("search", json!({"query": "covalente"})),
            ("list_dictations", json!({})),
        ] {
            let (is_error, text) = call(&server, tool, args);
            assert!(is_error, "{tool}");
            assert!(
                !text.contains("covalente") && !text.contains("chimie"),
                "{text}"
            );
        }
        assert!(!access_file(&AppPaths::new(tmp.path())).exists());
    }

    #[test]
    fn meetings_are_read_with_speakers_and_times() {
        let (tmp, server) = setup(true, false);
        let (err, list) = call(&server, "list_meetings", json!({}));
        assert!(!err);
        assert!(
            list.contains("id 1: Cours de chimie") && list.contains("summary"),
            "{list}"
        );
        let (err, all) = call(&server, "get_meeting", json!({"id": 1}));
        assert!(!err);
        assert!(all.contains("# Cours de chimie"));
        assert!(all.contains("Les liaisons chimiques."));
        assert!(
            all.contains("[01:05] Personne 1: La liaison covalente"),
            "{all}"
        );
        let (_, summary) = call(&server, "get_meeting", json!({"id": 1, "part": "summary"}));
        assert!(!summary.contains("covalente"));
        let (err, _) = call(&server, "get_meeting", json!({"id": 99}));
        assert!(err);
        // The last access is noted, without the request.
        let note: Value = serde_json::from_slice(
            &std::fs::read(access_file(&AppPaths::new(tmp.path()))).expect("note"),
        )
        .expect("json");
        let keys: Vec<&String> = note.as_object().expect("object").keys().collect();
        assert_eq!(keys, ["at_ms", "tool"]);
        assert_eq!(note["tool"], "get_meeting");
    }

    #[test]
    fn dictations_only_when_allowed() {
        let (_t, server) = setup(true, false);
        let (_, found) = call(&server, "search", json!({"query": "covalente"}));
        assert!(found.contains("meeting transcript (id 1"), "{found}");
        assert!(!found.contains("réviser"), "{found}");
        assert!(call(&server, "list_dictations", json!({})).0);
        let (_t2, server) = setup(true, true);
        let (_, found) = call(&server, "search", json!({"query": "covalente"}));
        assert!(
            found.contains("dictation") && found.contains("réviser"),
            "{found}"
        );
        let (err, list) = call(&server, "list_dictations", json!({}));
        assert!(!err && list.contains("Penser à réviser"));
    }

    #[test]
    fn the_server_never_writes_to_the_database() {
        let (tmp, server) = setup(true, true);
        let db = AppPaths::new(tmp.path()).db();
        let before = std::fs::read(&db).expect("db");
        for _ in 0..3 {
            call(&server, "search", json!({"query": "covalente"}));
            call(&server, "get_meeting", json!({"id": 1}));
        }
        assert_eq!(std::fs::read(&db).expect("db"), before);
    }
}
