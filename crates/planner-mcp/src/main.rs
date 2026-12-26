//! `planner-mcp`: Model Context Protocol server over stdio. Everything the assistant writes is stored
//! with source "assistant".
//!
//! Usage: `planner-mcp [--db <file>]` (also `PLANNER_DB`). The database must already exist: open the app once first.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use planner_core::{Engine, Source};
use planner_mcp::Server;

const HELP: &str = "planner-mcp: MCP server (stdio) for Life Planner\n\n\
Usage: planner-mcp [--db <file>]\n\n\
  --db <file>   the planner database (default: the app's own, also PLANNER_DB)\n\
  --help        this text\n\n\
The database is created by the app: open the app once first.";

fn default_db_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| planner_core::default_db_path(d.data_dir()))
}

fn run() -> Result<(), String> {
    let mut db: Option<PathBuf> = std::env::var("PLANNER_DB")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--db" => db = Some(PathBuf::from(args.next().ok_or("--db needs a file path")?)),
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            other => return Err(format!("unknown argument: {other}\n\n{HELP}")),
        }
    }
    let path = db
        .or_else(default_db_path)
        .ok_or("cannot work out where the database is; pass --db <file>")?;
    if !path.is_file() {
        return Err(format!(
            "the database {} does not exist: open the app once first (or pass --db <file>)",
            path.display()
        ));
    }
    let engine = Engine::open(&path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?
        .with_source(Source::Assistant);
    let mut server = Server::new(engine);

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle_line(&line) {
            writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("planner-mcp: {message}");
            ExitCode::FAILURE
        }
    }
}
