use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Local, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};

use crate::db;
use crate::error::{Error, Result};
use crate::model::Source;

/// Id of the idea seeded by migration 0001; tasks without an explicit idea go here.
pub const DEFAULT_IDEA_ID: &str = "00000000-0000-7000-8000-000000000001";
pub const DEFAULT_IDEA_TITLE: &str = "General";

/// Supplies "now" as ISO text (`2026-01-31T09:00:00Z`). Injected so tests are deterministic.
pub type Clock = Arc<dyn Fn() -> String + Send + Sync>;

fn system_clock() -> Clock {
    Arc::new(|| chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

/// The only way to read or change the planner's data. No UI types, no clock reads of its own
/// beyond the injected [`Clock`]. Every mutation runs in exactly one transaction.
pub struct Engine {
    pub(crate) conn: Connection,
    clock: Clock,
    source: Source,
}

/// What one mutation needs to know; computed once per transaction.
pub(crate) struct Ctx {
    pub now: String,
    pub source: Source,
}

impl Engine {
    /// Opens (and creates or migrates) the database file, using the system clock.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::open_with_clock(Some(path.as_ref()), system_clock())
    }

    /// A fresh in-memory database, using the system clock.
    pub fn open_in_memory() -> Result<Self> {
        Self::open_with_clock(None, system_clock())
    }

    /// `path = None` means in memory.
    pub fn open_with_clock(path: Option<&Path>, clock: Clock) -> Result<Self> {
        let mut conn = match path {
            Some(path) => Connection::open(path)?,
            None => Connection::open_in_memory()?,
        };
        db::configure(&conn)?;
        if let Some(path) = path {
            db::copy_before_upgrade(&conn, path)?;
        }
        db::migrate(&mut conn, &clock())?;
        Ok(Self {
            conn,
            clock,
            source: Source::User,
        })
    }

    /// Everything this engine creates is attributed to `source` (the source is recorded).
    pub fn with_source(mut self, source: Source) -> Self {
        self.source = source;
        self
    }

    pub fn source(&self) -> Source {
        self.source
    }

    /// Changes whenever ANOTHER connection (another program) commits to the database; it does not change
    /// for this engine's own writes. Cheap enough to poll about once a second.
    pub fn data_version(&self) -> Result<i64> {
        Ok(self.conn.query_row("PRAGMA data_version", [], |row| row.get(0))?)
    }

    /// Writes a consistent copy of the whole database to `path`, which must not exist yet.
    pub fn backup_to(&self, path: &Path) -> Result<()> {
        self.conn.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()])?;
        Ok(())
    }

    /// Runs `f` in one write transaction: commit on `Ok`, roll back on `Err`.
    pub(crate) fn tx<T>(&mut self, f: impl FnOnce(&Transaction, &Ctx) -> Result<T>) -> Result<T> {
        let cx = Ctx {
            now: (self.clock)(),
            source: self.source,
        };
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = f(&tx, &cx)?;
        tx.commit()?;
        Ok(out)
    }
}

/// The day a stored UTC timestamp falls on where the user is: just after midnight it is already the new day.
pub fn local_date(stamp: &str) -> Option<NaiveDate> {
    let at = DateTime::parse_from_rfc3339(stamp).ok()?;
    Some(at.with_timezone(&Local).date_naive())
}

pub(crate) fn not_found(kind: &'static str, id: &str) -> Error {
    Error::NotFound {
        kind,
        id: id.to_string(),
    }
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

pub(crate) fn clean_title(title: &str) -> Result<String> {
    let title = title.trim();
    if title.is_empty() {
        return Err(Error::EmptyTitle);
    }
    Ok(title.to_string())
}

/// Trims; an empty or missing value becomes `None`.
pub(crate) fn clean_optional(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

/// Sets `updated_at`. Fails with `NotFound` when the row does not exist.
pub(crate) fn touch(conn: &Connection, cx: &Ctx, table: &'static str, id: &str) -> Result<()> {
    let sql = format!("UPDATE {table} SET updated_at = ?1 WHERE id = ?2");
    if conn.execute(&sql, params![cx.now, id])? == 0 {
        return Err(not_found(table, id));
    }
    Ok(())
}

/// Deleting is only possible from the archive: the row must exist and already be archived.
pub(crate) fn require_archived(conn: &Connection, table: &'static str, id: &str) -> Result<()> {
    let archived: Option<Option<String>> = conn
        .query_row(&format!("SELECT archived_at FROM {table} WHERE id = ?1"), [id], |row| {
            row.get(0)
        })
        .optional()?;
    match archived {
        None => Err(not_found(table, id)),
        Some(None) => Err(Error::InvalidInput("archive it first".to_string())),
        Some(Some(_)) => Ok(()),
    }
}

/// Sets `last_move_at` to now on each idea and all of its ancestors (extra parents too).
pub(crate) fn bump_last_move(conn: &Connection, cx: &Ctx, idea_ids: &[String]) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "WITH RECURSIVE edges(child, parent) AS (
             SELECT id, parent_id FROM idea WHERE parent_id IS NOT NULL
             UNION SELECT idea_id, parent_id FROM idea_extra_parent
         ),
         chain(id) AS (SELECT ?1 UNION SELECT e.parent FROM edges e JOIN chain c ON e.child = c.id)
         UPDATE idea SET last_move_at = ?2 WHERE id IN (SELECT id FROM chain)",
    )?;
    for id in idea_ids {
        stmt.execute(params![id, cx.now])?;
    }
    Ok(())
}
