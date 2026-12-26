//! A dated copy of the database at start-up; the newest few are kept.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use planner_core::Engine;

/// How many daily backups are kept.
pub const KEEP: usize = 7;

fn backup_name(day: NaiveDate) -> String {
    format!("planner-{}.db", day.format("%Y%m%d"))
}

/// `planner-YYYYMMDD.db` and nothing else; other files in the folder are never touched.
fn is_backup_name(name: &str) -> bool {
    name.strip_prefix("planner-")
        .and_then(|rest| rest.strip_suffix(".db"))
        .is_some_and(|digits| digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Writes `<db folder>/backups/planner-YYYYMMDD.db` unless today's copy already exists, then removes the
/// oldest backups beyond `keep`. Returns the new backup's path when one was written.
pub fn backup_on_start(engine: &Engine, db_path: &Path, today: NaiveDate, keep: usize) -> io::Result<Option<PathBuf>> {
    let dir = db_path.parent().unwrap_or(Path::new(".")).join("backups");
    fs::create_dir_all(&dir)?;
    let target = dir.join(backup_name(today));
    let written = if target.exists() {
        None
    } else {
        engine.backup_to(&target).map_err(io::Error::other)?;
        Some(target)
    };
    prune(&dir, keep)?;
    Ok(written)
}

fn prune(dir: &Path, keep: usize) -> io::Result<()> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_backup_name(n))
        .collect();
    names.sort();
    let excess = names.len().saturating_sub(keep);
    for name in &names[..excess] {
        fs::remove_file(dir.join(name))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
    }

    #[test]
    fn only_dated_backup_names_count() {
        assert!(is_backup_name("planner-20261116.db"));
        assert!(!is_backup_name("planner.db"));
        assert!(!is_backup_name("planner-2026.db"));
        assert!(!is_backup_name("planner-20261116.db-wal"));
        assert!(!is_backup_name("notes-20261116.db"));
    }

    #[test]
    fn one_backup_per_day_and_the_newest_seven_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("planner.db");
        let engine = Engine::open(&db).unwrap();
        let backups = dir.path().join("backups");
        fs::create_dir_all(&backups).unwrap();
        fs::write(backups.join("keep-me.txt"), "x").unwrap();

        for d in 1..=9 {
            assert!(backup_on_start(&engine, &db, day(d), KEEP).unwrap().is_some());
        }
        // Starting twice on the same day does not make a second copy.
        assert!(backup_on_start(&engine, &db, day(9), KEEP).unwrap().is_none());

        let mut names: Vec<String> = fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names.len(), 8, "{names:?}"); // 7 backups + the unrelated file
        assert_eq!(names[0], "keep-me.txt");
        assert_eq!(names[1], "planner-20261103.db");
        assert_eq!(names[7], "planner-20261109.db");

        // A backup is a working database.
        let restored = Engine::open(backups.join("planner-20261109.db")).unwrap();
        assert_eq!(restored.list_ideas(false).unwrap().len(), 1);
    }
}
