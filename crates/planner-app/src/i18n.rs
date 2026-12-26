//! UI strings. Every user-visible text lives in `assets/locales/<lang>.json` and is looked up by key.
//! Romanian is the reference language and the fallback; English has the same keys (a test checks it).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

const RO: &str = include_str!("../../../assets/locales/ro.json");
const EN: &str = include_str!("../../../assets/locales/en.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Ro,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ro => "ro",
            Lang::En => "en",
        }
    }

    /// "en" or anything else (Romanian).
    pub fn parse(value: &str) -> Self {
        match value.trim().to_lowercase().as_str() {
            "en" => Lang::En,
            _ => Lang::Ro,
        }
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// The language of a first run: Romanian where the system speaks it, English everywhere else.
pub fn system_lang() -> Lang {
    match sys_locale::get_locale() {
        Some(locale) if locale.to_lowercase().starts_with("ro") => Lang::Ro,
        _ => Lang::En,
    }
}

pub fn set_lang(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == Lang::En as u8 {
        Lang::En
    } else {
        Lang::Ro
    }
}

fn strings(lang: Lang) -> &'static HashMap<String, String> {
    static RO_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    static EN_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    let (cell, raw, name) = match lang {
        Lang::Ro => (&RO_MAP, RO, "ro"),
        Lang::En => (&EN_MAP, EN, "en"),
    };
    cell.get_or_init(|| {
        serde_json::from_str(raw).unwrap_or_else(|_| panic!("assets/locales/{name}.json must be a flat string map"))
    })
}

/// The text for `key` in `lang`; a key missing there falls back to Romanian, then to the key itself.
fn lookup(lang: Lang, key: &str) -> Option<&'static str> {
    strings(lang)
        .get(key)
        .or_else(|| strings(Lang::Ro).get(key))
        .map(String::as_str)
}

/// The text for `key`. A missing key shows as the key itself, so the gap is visible (a test also catches it).
pub fn tr(key: &str) -> &'static str {
    lookup(lang(), key).unwrap_or_else(|| Box::leak(key.to_string().into_boxed_str()) as &'static str)
}

/// Like [`tr`], replacing each `{name}` with its value.
pub fn trf(key: &str, args: &[(&str, &str)]) -> String {
    let mut text = tr(key).to_string();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn source_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                source_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// Every string key passed to the lookup functions as a literal in the sources, as (file, key).
    fn used_keys() -> Vec<(String, String)> {
        let mut files = vec![];
        source_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let mut keys = vec![];
        for file in files {
            // This file only mentions the call names in its own scanner.
            if file.ends_with("i18n.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            for marker in ["tr(", "trf("] {
                for (at, _) in text.match_indices(marker) {
                    // Skip longer names that merely end in `tr` (e.g. `str(`).
                    if text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    // rustfmt may put the key on the next line.
                    let rest = text[at + marker.len()..].trim_start();
                    let Some(rest) = rest.strip_prefix('"') else { continue };
                    if let Some(end) = rest.find('"') {
                        keys.push((file.display().to_string(), rest[..end].to_string()));
                    }
                }
            }
        }
        keys
    }

    #[test]
    fn every_key_used_in_the_code_exists() {
        let keys = used_keys();
        assert!(
            keys.len() > 20,
            "the scan found only {} keys; is it broken?",
            keys.len()
        );
        for (file, key) in keys {
            assert!(
                strings(Lang::Ro).contains_key(&key) && strings(Lang::En).contains_key(&key),
                "{file}: missing string {key:?} in ro.json or en.json"
            );
        }
    }

    #[test]
    fn no_string_in_ro_json_is_unused_or_empty() {
        let used: std::collections::HashSet<_> = used_keys().into_iter().map(|(_, k)| k).collect();
        for (key, value) in strings(Lang::Ro) {
            assert!(!value.trim().is_empty(), "empty string for {key}");
            // Keys built at run time are listed under a shared prefix in the code; those are checked by hand.
            assert!(
                used.contains(key) || key.starts_with("dyn.") || key.starts_with("test."),
                "unused string {key:?}"
            );
        }
    }

    #[test]
    fn english_has_exactly_the_romanian_keys() {
        let ro: std::collections::BTreeSet<_> = strings(Lang::Ro).keys().collect();
        let en: std::collections::BTreeSet<_> = strings(Lang::En).keys().collect();
        assert_eq!(ro, en);
        for (key, value) in strings(Lang::En) {
            assert!(!value.trim().is_empty(), "empty English string for {key}");
            // Placeholders must survive translation.
            let names = |t: &str| {
                let mut v: Vec<String> = t
                    .split('{')
                    .skip(1)
                    .filter_map(|r| r.split('}').next().map(str::to_string))
                    .collect();
                v.sort();
                v
            };
            assert_eq!(
                names(value),
                names(&strings(Lang::Ro)[key]),
                "placeholders differ in {key}"
            );
        }
    }

    #[test]
    fn placeholders_are_replaced() {
        assert_eq!(trf("test.placeholder", &[("n", "3")]), "Ai 3 de făcut");
    }
}
