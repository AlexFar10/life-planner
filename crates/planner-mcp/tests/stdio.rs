//! Runs the real `planner-mcp` binary over pipes against a temporary database, like an MCP client would.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use planner_core::{Engine, Source};
use serde_json::{json, Value};

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
}

impl Client {
    fn start(db: &Path) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_planner-mcp"))
            .arg("--db")
            .arg(db)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start planner-mcp");
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Client {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn send_raw(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON: {line:?} ({e})"))
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send_raw(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string());
        let reply = self.read();
        assert_eq!(reply["id"], id, "{reply}");
        reply
    }

    fn initialize(&mut self) -> Value {
        let reply = self.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
        );
        self.send_raw(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string());
        reply
    }

    /// Calls a tool; returns (is_error, text).
    fn tool(&mut self, name: &str, arguments: Value) -> (bool, String) {
        let reply = self.request("tools/call", json!({"name": name, "arguments": arguments}));
        let result = &reply["result"];
        assert!(result.is_object(), "{reply}");
        (
            result["isError"].as_bool().unwrap(),
            result["content"][0]["text"].as_str().unwrap().to_string(),
        )
    }

    fn ok(&mut self, name: &str, arguments: Value) -> Value {
        let (is_error, text) = self.tool(name, arguments);
        assert!(!is_error, "{name} failed: {text}");
        serde_json::from_str(&text).unwrap()
    }

    fn finish(mut self) {
        drop(self.stdin.take());
        let status = self.child.wait().unwrap();
        assert!(status.success());
    }
}

/// A database the app would have made: created by the user's engine, then closed.
fn make_db() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("planner.db");
    Engine::open(&path).unwrap();
    (dir, path)
}

#[test]
fn initialize_negotiates_the_version_and_lists_tools_without_confirm_or_delete() {
    let (_dir, db) = make_db();
    let mut c = Client::start(&db);
    let init = c.initialize();
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "planner-mcp");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    let list = c.request("tools/list", json!({}));
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for wanted in ["today", "add_idea", "get_idea", "add_note", "add_trip_cost", "search"] {
        assert!(names.contains(&wanted), "missing {wanted}");
    }
    for name in &names {
        for banned in ["confirm", "delete", "remove", "archive"] {
            assert!(!name.contains(banned), "{name} must not be offered");
        }
    }
    // A newer version than the server knows gets the server's newest.
    let newer = c.request("initialize", json!({"protocolVersion": "2099-01-01"}));
    assert_eq!(newer["result"]["protocolVersion"], "2025-11-25");
    c.finish();
}

#[test]
fn ping_unknown_methods_and_garbage_are_answered_sensibly() {
    let (_dir, db) = make_db();
    let mut c = Client::start(&db);
    assert_eq!(c.request("ping", json!({}))["result"], json!({}));
    assert_eq!(c.request("resources/list", json!({}))["error"]["code"], -32601);
    c.send_raw("this is not json");
    let reply = c.read();
    assert_eq!(reply["error"]["code"], -32700);
    assert!(reply["id"].is_null());
    // The server is still alive afterwards.
    assert_eq!(c.request("ping", json!({}))["result"], json!({}));
    // An unknown tool is a protocol error; bad arguments are a tool error the assistant can read.
    assert_eq!(
        c.request("tools/call", json!({"name": "confirm", "arguments": {}}))["error"]["code"],
        -32602
    );
    let (is_error, text) = c.tool("add_idea", json!({}));
    assert!(is_error);
    assert!(text.contains("title"), "{text}");
    let (is_error, text) = c.tool("add_note", json!({"title": "t", "date": "nonsense"}));
    assert!(is_error && text.contains("date"), "{text}");
    c.finish();
}

#[test]
fn an_idea_added_through_the_server_can_be_read_back_with_its_source() {
    let (_dir, db) = make_db();
    let mut c = Client::start(&db);
    c.initialize();
    let idea = c.ok(
        "add_idea",
        json!({"title": "Curs de fotografie", "description": "de explorat"}),
    );
    assert_eq!(idea["title"], "Curs de fotografie");
    assert_eq!(idea["source"], "assistant");
    let id = idea["id"].as_str().unwrap();

    c.ok(
        "add_note",
        json!({"title": "Am citit trei articole", "idea_ids": [id], "date": "2026-11-16"}),
    );
    c.ok(
        "add_task",
        json!({"title": "Compară metodele", "idea_ids": [id], "due_date": "2026-11-20"}),
    );

    let got = c.ok("get_idea", json!({"id": id}));
    assert_eq!(got["idea"]["title"], "Curs de fotografie");
    assert_eq!(got["notes"].as_array().unwrap().len(), 1);
    assert_eq!(got["tasks"].as_array().unwrap().len(), 1);

    let today = c.ok("today", json!({"today": "2026-11-16"}));
    assert_eq!(today["today"], "2026-11-16");
    assert!(!today["overview"]["ideas"].as_array().unwrap().is_empty());
    c.finish();
}

#[test]
fn an_article_is_recorded_as_the_assistants_and_can_be_edited() {
    let (_dir, db) = make_db();
    let mut c = Client::start(&db);
    c.initialize();
    let article = c.ok(
        "add_note",
        json!({"title": "Cum alegi balamalele", "labels": ["articol"], "body": "De la un forum"}),
    );
    assert_eq!(article["source"], "assistant");
    let id = article["id"].as_str().unwrap().to_string();

    let user = Engine::open(&db).unwrap();
    assert_eq!(user.source(), Source::User);
    c.ok("update_note", json!({"id": id, "body": "Cu amortizor"}));
    assert_eq!(user.get_note(&id).unwrap().body, "Cu amortizor");
    let articles = c.ok("list_notes", json!({"label": "Articol"}));
    assert_eq!(articles.as_array().unwrap().len(), 1);
    c.finish();
}

#[test]
fn what_the_server_writes_is_seen_by_another_connection_through_data_version() {
    let (_dir, db) = make_db();
    let app = Engine::open(&db).unwrap();
    let before = app.data_version().unwrap();
    let mut c = Client::start(&db);
    c.initialize();
    c.ok("add_idea", json!({"title": "O idee nouă"}));
    assert_ne!(
        app.data_version().unwrap(),
        before,
        "the app polls this to know it must reload"
    );
    assert!(app.list_ideas(false).unwrap().iter().any(|i| i.title == "O idee nouă"));
    c.finish();
}

#[test]
fn notes_trips_and_search_work_end_to_end() {
    let (_dir, db) = make_db();
    let mut c = Client::start(&db);
    c.initialize();
    let idea = c.ok("add_idea", json!({"title": "Grădina de pe balcon"}));
    let note = c.ok(
        "add_note",
        json!({"title": "Gânduri", "body": "Vezi [[Grădina de pe balcon]]."}),
    );
    assert_eq!(note["links"].as_array().unwrap().len(), 1);
    let linked = c.ok("list_notes", json!({"linked_kind": "idea", "linked_id": idea["id"]}));
    assert_eq!(linked.as_array().unwrap().len(), 1);
    let (is_error, _) = c.tool("list_notes", json!({"linked_kind": "idea"}));
    assert!(is_error, "kind without id is refused");

    let hits = c.ok("search", json!({"query": "balcon"}));
    assert!(!hits.as_array().unwrap().is_empty());

    let trip = c.ok(
        "add_trip",
        json!({"title": "Conferință", "start_date": "2026-12-01", "end_date": "2026-12-03"}),
    );
    let tid = trip["id"].as_str().unwrap();
    c.ok(
        "add_trip_cost",
        json!({"trip_id": tid, "label": "Bilet", "amount": "123.45", "currency": "eur"}),
    );
    c.ok(
        "add_trip_cost",
        json!({"trip_id": tid, "label": "Cazare", "amount": 100, "currency": "EUR"}),
    );
    c.ok("add_trip_prep", json!({"trip_id": tid, "label": "Rezervă cazarea"}));
    let trips = c.ok("list_trips", json!({}));
    assert_eq!(trips[0]["totals"][0]["currency"], "EUR");
    assert_eq!(trips[0]["totals"][0]["amount_minor"], 22345);
    assert_eq!(trips[0]["preps"].as_array().unwrap().len(), 1);
    let (is_error, text) = c.tool(
        "add_trip_cost",
        json!({"trip_id": tid, "label": "x", "amount": "1.234", "currency": "EUR"}),
    );
    assert!(is_error && text.contains("amount"), "{text}");
    c.finish();
}

#[test]
fn a_missing_database_stops_with_a_clear_message() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nu-exista.db");
    let out = Command::new(env!("CARGO_BIN_EXE_planner-mcp"))
        .arg("--db")
        .arg(&missing)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(message.contains("open the app once first"), "{message}");
    assert!(!missing.exists(), "the server must not create the database");
}

#[test]
fn notes_and_trips_from_the_assistant_record_their_source() {
    let (_dir, db) = make_db();
    let mut c = Client::start(&db);
    c.initialize();
    let note = c.ok("add_note", json!({"title": "Gânduri", "body": "unu"}));
    assert_eq!(note["source"], "assistant");
    let id = note["id"].as_str().unwrap().to_string();
    let trip = c.ok("add_trip", json!({"title": "Conferință"}));
    let tid = trip["id"].as_str().unwrap().to_string();
    let cost = c.ok(
        "add_trip_cost",
        json!({"trip_id": tid, "label": "Bilet", "amount": "10.50", "currency": "EUR"}),
    );
    assert_eq!(cost["source"], "assistant");
    c.ok("add_trip_prep", json!({"trip_id": tid, "label": "Viza"}));
    let edited = c.ok("update_note", json!({"id": id, "body": "doi"}));
    assert_eq!(edited["body"], "doi");
    c.finish();
}
