//! Reading tool arguments with clear error messages (the assistant sees them and can correct itself).

use chrono::NaiveDate;
use serde_json::{Map, Value};

pub struct Args<'a>(pub &'a Map<String, Value>);

fn wrong(key: &str, expected: &str) -> String {
    format!("argument '{key}' must be {expected}")
}

pub fn parse_date(key: &str, text: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").map_err(|_| wrong(key, "a date written YYYY-MM-DD"))
}

impl Args<'_> {
    fn raw(&self, key: &str) -> Option<&Value> {
        self.0.get(key).filter(|v| !v.is_null())
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn opt_str(&self, key: &str) -> Result<Option<String>, String> {
        match self.raw(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(wrong(key, "a string")),
        }
    }

    pub fn str(&self, key: &str) -> Result<String, String> {
        self.opt_str(key)?
            .ok_or_else(|| format!("missing required argument '{key}'"))
    }

    /// Absent → `None` (leave as is); null or empty → `Some(None)` (clear); text → `Some(Some(text))`.
    pub fn nullable_str(&self, key: &str) -> Result<Option<Option<String>>, String> {
        if !self.has(key) {
            return Ok(None);
        }
        Ok(Some(self.opt_str(key)?.filter(|s| !s.trim().is_empty())))
    }

    pub fn opt_date(&self, key: &str) -> Result<Option<NaiveDate>, String> {
        self.opt_str(key)?.map(|s| parse_date(key, &s)).transpose()
    }

    pub fn nullable_date(&self, key: &str) -> Result<Option<Option<NaiveDate>>, String> {
        match self.nullable_str(key)? {
            None => Ok(None),
            Some(None) => Ok(Some(None)),
            Some(Some(s)) => Ok(Some(Some(parse_date(key, &s)?))),
        }
    }

    pub fn opt_bool(&self, key: &str) -> Result<Option<bool>, String> {
        match self.raw(key) {
            None => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(_) => Err(wrong(key, "true or false")),
        }
    }

    /// `None` when absent, `Some(None)` when null or empty (clear), `Some(Some(v))` otherwise.
    pub fn nullable_enum<T>(
        &self,
        key: &str,
        parse: fn(&str) -> planner_core::Result<T>,
    ) -> Result<Option<Option<T>>, String> {
        if !self.has(key) {
            return Ok(None);
        }
        Ok(Some(self.opt_enum(key, parse)?))
    }

    pub fn list(&self, key: &str) -> Result<Vec<String>, String> {
        match self.raw(key) {
            None => Ok(Vec::new()),
            Some(Value::Array(items)) => items
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| wrong(key, "a list of strings"))
                })
                .collect(),
            Some(_) => Err(wrong(key, "a list of strings")),
        }
    }

    /// Absent leaves the list as it is; an empty one clears it.
    pub fn opt_list(&self, key: &str) -> Result<Option<Vec<String>>, String> {
        if !self.has(key) {
            return Ok(None);
        }
        self.list(key).map(Some)
    }

    /// An enum written as text, checked with the type's own `parse`.
    pub fn opt_enum<T>(&self, key: &str, parse: fn(&str) -> planner_core::Result<T>) -> Result<Option<T>, String> {
        self.opt_str(key)?
            .map(|s| parse(s.trim()).map_err(|_| format!("argument '{key}' has an unknown value: {s}")))
            .transpose()
    }

    pub fn enum_<T>(&self, key: &str, parse: fn(&str) -> planner_core::Result<T>) -> Result<T, String> {
        self.opt_enum(key, parse)?
            .ok_or_else(|| format!("missing required argument '{key}'"))
    }

    /// An amount as text ("123.45") or a JSON number, in minor units.
    pub fn amount(&self, key: &str) -> Result<i64, String> {
        let text = match self.raw(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(_) => return Err(wrong(key, "an amount like 123.45")),
            None => return Err(format!("missing required argument '{key}'")),
        };
        planner_core::parse_amount(&text)
            .ok_or_else(|| wrong(key, "an amount like 123.45 (at most two decimals, not negative)"))
    }
}
