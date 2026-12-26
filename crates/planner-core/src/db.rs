use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::engine::{DEFAULT_IDEA_ID, DEFAULT_IDEA_TITLE};
use crate::error::{Error, Result};
use crate::{convert, search};

/// The schema version this build creates and understands (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = 16;

const MIGRATION_0001: &str = include_str!("migrations/0001_init.sql");
const MIGRATION_0002: &str = include_str!("migrations/0002_articles_notes_trips.sql");
const MIGRATION_0003: &str = include_str!("migrations/0003_notes_trips_provenance.sql");
const MIGRATION_0004: &str = include_str!("migrations/0004_archive_tasks_trips.sql");
const MIGRATION_0006: &str = include_str!("migrations/0006_attachments.sql");
const MIGRATION_0007: &str = include_str!("migrations/0007_experiments.sql");
const MIGRATION_0008: &str = include_str!("migrations/0008_idea_parents.sql");
const MIGRATION_0009: &str = include_str!("migrations/0009_task_priority.sql");
const MIGRATION_0010: &str = include_str!("migrations/0010_article_assessment.sql");
const MIGRATION_0011: &str = include_str!("migrations/0011_experiment_hypothesis.sql");
const MIGRATION_0012: &str = include_str!("migrations/0012_report_category.sql");
const MIGRATION_0013: &str = include_str!("migrations/0013_trip_notes.sql");
const MIGRATION_0014: &str = include_str!("migrations/0014_search_experiments.sql");
const MIGRATION_0015: &str = include_str!("migrations/0015_task_description.sql");
const MIGRATION_0016: &str = include_str!("migrations/0016_one_kind_of_note.sql");
const MIGRATION_0005: &str = include_str!("migrations/0005_idea_rejected.sql");

/// Per-connection settings. Foreign keys must be switched on for every connection.
pub(crate) fn configure(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    // In-memory databases answer "memory" here, which is fine.
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    Ok(())
}

/// The database inside the system's data folder. The app was called Academic Planner before: where that folder
/// has a database and the new one does not, it stays in use, so nothing has to be moved.
pub fn default_db_path(data_dir: &Path) -> PathBuf {
    let [new, before] = ["Life-Planner", "Academic-Planner-v2"].map(|dir| data_dir.join(dir).join("planner.db"));
    if !new.exists() && before.exists() {
        before
    } else {
        new
    }
}

/// Before a database written by an older version is changed, a copy of it is kept beside it, in
/// `backups/before-v<new version>.db`. One that is already there is left alone: it is the older one.
pub(crate) fn copy_before_upgrade(conn: &Connection, path: &Path) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version == 0 || version >= SCHEMA_VERSION {
        return Ok(());
    }
    let dir = path.parent().unwrap_or(Path::new(".")).join("backups");
    let target = dir.join(format!("before-v{SCHEMA_VERSION}.db"));
    if target.exists() {
        return Ok(());
    }
    let failed = |e: std::io::Error| Error::InvalidData(format!("no copy could be made before the upgrade: {e}"));
    std::fs::create_dir_all(&dir).map_err(failed)?;
    // Whole, with what is still in the write-ahead log.
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy()])?;
    Ok(())
}

/// Brings the database up to [`SCHEMA_VERSION`] in one transaction; running it again does nothing.
pub(crate) fn migrate(conn: &mut Connection, now: &str) -> Result<()> {
    migrate_to(conn, now, SCHEMA_VERSION)
}

/// Like [`migrate`] but stops at `target`; lets tests build a database as an older version left it.
pub(crate) fn migrate_to(conn: &mut Connection, now: &str, target: i64) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if found > SCHEMA_VERSION {
        return Err(Error::SchemaTooNew {
            found,
            supported: SCHEMA_VERSION,
        });
    }
    for version in (found + 1)..=target {
        match version {
            1 => migration_0001(&tx, now)?,
            2 => migration_0002(&tx)?,
            3 => tx.execute_batch(MIGRATION_0003)?,
            4 => tx.execute_batch(MIGRATION_0004)?,
            5 => migration_0005(&tx)?,
            6 => tx.execute_batch(MIGRATION_0006)?,
            7 => tx.execute_batch(MIGRATION_0007)?,
            8 => tx.execute_batch(MIGRATION_0008)?,
            9 => tx.execute_batch(MIGRATION_0009)?,
            10 => tx.execute_batch(MIGRATION_0010)?,
            11 => tx.execute_batch(MIGRATION_0011)?,
            12 => tx.execute_batch(MIGRATION_0012)?,
            13 => tx.execute_batch(MIGRATION_0013)?,
            14 => tx.execute_batch(MIGRATION_0014)?,
            15 => tx.execute_batch(MIGRATION_0015)?,
            16 => {
                tx.execute_batch(MIGRATION_0016)?;
                convert::color_themes(&tx)?;
                convert::everything_to_notes(&tx)?;
            }
            other => unreachable!("no migration {other}"),
        }
        tx.pragma_update(None, "user_version", version)?;
    }
    if found < 16 && target >= 16 {
        // What was copied into notes, and rows older than the search index itself. Done after every migration,
        // because the index reads columns that later migrations add.
        search::rebuild(&tx)?;
    }
    tx.commit()?;
    Ok(())
}

fn migration_0001(tx: &Transaction, now: &str) -> Result<()> {
    tx.execute_batch(MIGRATION_0001)?;
    tx.execute(
        "INSERT INTO idea (id, parent_id, position, title, last_move_at, source, created_at, updated_at)
         VALUES (?1, NULL, 0, ?2, ?3, 'user', ?3, ?3)",
        rusqlite::params![DEFAULT_IDEA_ID, DEFAULT_IDEA_TITLE, now],
    )?;
    Ok(())
}

fn migration_0002(tx: &Transaction) -> Result<()> {
    tx.execute_batch(MIGRATION_0002)?;
    Ok(())
}

/// Allows the idea state "rejected". SQLite cannot alter a CHECK in place, and rebuilding `idea` would have to
/// rebuild every table that points at it; so the CHECK text is loosened in the schema itself (the documented way
/// to relax a constraint). No row changes.
fn migration_0005(tx: &Transaction) -> Result<()> {
    let schema_version: i64 = tx.pragma_query_value(None, "schema_version", |row| row.get(0))?;
    tx.execute_batch(MIGRATION_0005)?;
    tx.pragma_update(None, "schema_version", schema_version + 1)?;
    tx.execute_batch("PRAGMA writable_schema = OFF;")?;
    Ok(())
}
