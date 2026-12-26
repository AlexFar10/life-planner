//! Where the data lives and how the program is started: `--db <path>`, `PLANNER_DB`.

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use planner_core::Engine;

use crate::backup;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub db: Option<PathBuf>,
    pub help: bool,
}

impl Args {
    /// `env_db` is the value of `PLANNER_DB`; `--db` wins over it.
    pub fn parse(args: impl Iterator<Item = String>, env_db: Option<String>) -> Result<Args, String> {
        let mut parsed = Args {
            db: env_db.filter(|v| !v.trim().is_empty()).map(PathBuf::from),
            ..Default::default()
        };
        let mut args = args;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--db" => {
                    let path = args
                        .next()
                        .ok_or_else(|| crate::i18n::tr("cli.db_needs_path").to_string())?;
                    parsed.db = Some(PathBuf::from(path));
                }
                "--help" | "-h" => parsed.help = true,
                other => return Err(crate::i18n::trf("cli.unknown_arg", &[("arg", other)])),
            }
        }
        Ok(parsed)
    }
}

/// `~/Library/Application Support/Life-Planner/planner.db` on macOS (the platform's data folder elsewhere), or the
/// one from under the old name of the app.
pub fn default_db_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| planner_core::default_db_path(d.data_dir()))
}

/// Opens the database the arguments ask for, and says where it is.
pub fn open(args: &Args, today: NaiveDate) -> Result<(Engine, PathBuf), String> {
    let path = match &args.db {
        Some(path) => path.clone(),
        None => default_db_path().ok_or_else(|| crate::i18n::tr("cli.no_data_dir").to_string())?,
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let engine = Engine::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    backup_quietly(&engine, &path, today);
    Ok((engine, path))
}

fn backup_quietly(engine: &Engine, path: &Path, today: NaiveDate) {
    if let Err(e) = backup::backup_on_start(engine, path, today, backup::KEEP) {
        eprintln!(
            "{}",
            crate::i18n::trf("cli.backup_failed", &[("detail", &e.to_string())])
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env: Option<&str>) -> Result<Args, String> {
        Args::parse(args.iter().map(|s| s.to_string()), env.map(str::to_string))
    }

    #[test]
    fn arguments_and_environment() {
        assert_eq!(parse(&[], None).unwrap(), Args::default());
        assert_eq!(
            parse(&["--db", "/tmp/x.db"], None).unwrap().db,
            Some(PathBuf::from("/tmp/x.db"))
        );
        assert_eq!(
            parse(&[], Some("/tmp/env.db")).unwrap().db,
            Some(PathBuf::from("/tmp/env.db"))
        );
        // The flag wins over the environment; an empty variable is ignored.
        assert_eq!(
            parse(&["--db", "/tmp/a.db"], Some("/tmp/env.db")).unwrap().db,
            Some(PathBuf::from("/tmp/a.db"))
        );
        assert_eq!(parse(&[], Some("  ")).unwrap().db, None);
        assert!(parse(&["--db"], None).is_err());
        assert!(parse(&["--wat"], None).is_err());
    }
    #[test]
    fn a_custom_database_is_created_and_backed_up() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("nested").join("mine.db");
        let today = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        let (engine, opened) = open(
            &Args {
                db: Some(db.clone()),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        assert_eq!(opened, db);
        assert_eq!(engine.list_ideas(false).unwrap().len(), 1);
        assert!(tmp
            .path()
            .join("nested")
            .join("backups")
            .join("planner-20261116.db")
            .exists());
    }
}
