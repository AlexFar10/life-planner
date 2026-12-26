//! The few preferences kept between runs: the color theme, the language and whether to look for updates, in `settings.json` next to the
//! database. A missing or unreadable file means "use the default".

use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use crate::i18n::Lang;
use crate::theme::ThemeMode;

/// `settings.json` in the folder of the database file.
pub fn path_for(db: &Path) -> Option<PathBuf> {
    db.parent().map(|dir| dir.join("settings.json"))
}

/// What was saved; a part that is missing has its default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub theme: Option<ThemeMode>,
    pub lang: Option<Lang>,
    /// Look for a new version once a day.
    pub check_updates: bool,
    /// The day of the last look.
    pub checked_on: Option<NaiveDate>,
}

pub fn load(path: &Path) -> Saved {
    let value: serde_json::Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let get = |key: &str| value.get(key).and_then(|v| v.as_str());
    Saved {
        theme: get("theme").map(ThemeMode::parse),
        lang: get("lang").map(Lang::parse),
        check_updates: value.get("check_updates").and_then(|v| v.as_bool()).unwrap_or(true),
        checked_on: get("checked_on").and_then(crate::dates::parse_iso),
    }
}

pub fn save(path: &Path, saved: &Saved) -> std::io::Result<()> {
    let body = serde_json::json!({
        "theme": saved.theme.unwrap_or_default().name(),
        "lang": saved.lang.unwrap_or_default().code(),
        "check_updates": saved.check_updates,
        "checked_on": saved.checked_on.map(|d| d.format("%Y-%m-%d").to_string()),
    });
    std::fs::write(path, serde_json::to_string_pretty(&body).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_is_kept_between_runs() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_for(&dir.path().join("planner.db")).unwrap();
        let fresh = load(&path);
        assert_eq!((fresh.theme, fresh.lang), (None, None));
        assert!(fresh.check_updates && fresh.checked_on.is_none());
        for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
            let saved = Saved {
                theme: Some(mode),
                lang: Some(Lang::En),
                check_updates: false,
                checked_on: NaiveDate::from_ymd_opt(2026, 11, 16),
            };
            save(&path, &saved).unwrap();
            assert_eq!(load(&path), saved);
        }
        // Written by a version that did not know about updates.
        std::fs::write(&path, r#"{"theme":"dark","lang":"en"}"#).unwrap();
        assert!(load(&path).check_updates);
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load(&path), fresh);
    }
}
