//! MCP (Model Context Protocol) server logic: JSON-RPC 2.0, one message per line, tools only.
//!
//! The server owns an [`Engine`] opened with `Source::Assistant`, so every row it creates records that source.
//! There is deliberately no tool to confirm, delete or archive anything: the user does those in the app.

mod args;
mod tools;

use planner_core::Engine;
use serde_json::{json, Value};

pub use tools::tool_definitions;

/// Newest first. The server answers with the client's version when it knows it, else the newest.
pub const PROTOCOL_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

const INSTRUCTIONS: &str = "Life Planner: a simple planner for one person: ideas (a tree), tasks, notes, \
trips. Notes carry labels in the words of the user. Everything you create or change is marked as yours; you cannot \
delete or archive. Dates are YYYY-MM-DD. Call `today` first for an overview.";

pub struct Server {
    engine: Engine,
}

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

impl Server {
    pub fn new(engine: Engine) -> Self {
        Self { engine }
    }

    /// Handles one line of input; returns the line to send back, if any (notifications get none).
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let reply = match serde_json::from_str::<Value>(line) {
            Ok(message) => self.handle(message),
            Err(e) => Some(error(&Value::Null, PARSE_ERROR, &format!("parse error: {e}"))),
        };
        reply.map(|v| v.to_string())
    }

    pub fn handle(&mut self, message: Value) -> Option<Value> {
        let Some(object) = message.as_object() else {
            return Some(error(&Value::Null, INVALID_REQUEST, "a request must be a JSON object"));
        };
        // A message without an id is a notification: never answered.
        let id = object.get("id").cloned();
        let Some(method) = object.get("method").and_then(Value::as_str) else {
            // Responses from the client (to requests we never send) are ignored.
            return id.map(|id| error(&id, INVALID_REQUEST, "missing method"));
        };
        let id = id?;
        let params = object.get("params").cloned().unwrap_or(Value::Null);
        Some(match method {
            "initialize" => reply(&id, self.initialize(&params)),
            "ping" => reply(&id, json!({})),
            "tools/list" => reply(&id, json!({"tools": tool_definitions()})),
            "tools/call" => self.call(&id, &params),
            _ => error(&id, METHOD_NOT_FOUND, &format!("method not found: {method}")),
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let wanted = params.get("protocolVersion").and_then(Value::as_str);
        let version = wanted
            .filter(|v| PROTOCOL_VERSIONS.contains(v))
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "planner-mcp", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS,
        })
    }

    fn call(&mut self, id: &Value, params: &Value) -> Value {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return error(id, INVALID_PARAMS, "tools/call needs a tool name");
        };
        if !tool_definitions().iter().any(|t| t["name"] == name) {
            return error(id, INVALID_PARAMS, &format!("unknown tool: {name}"));
        }
        let empty = serde_json::Map::new();
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(map)) => map,
            Some(_) => return error(id, INVALID_PARAMS, "arguments must be an object"),
        };
        // Tool failures are results with isError, so the assistant can read the message and try again.
        let (text, is_error) = match tools::call(&mut self.engine, name, arguments) {
            Ok(value) => (value.to_string(), false),
            Err(message) => (message, true),
        };
        reply(
            id,
            json!({"content": [{"type": "text", "text": text}], "isError": is_error}),
        )
    }
}
