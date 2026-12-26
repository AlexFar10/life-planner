//! Life Planner core: a fixed model (ideas, tasks, notes, trips) in SQLite,
//! and the UI-free [`Engine`] that is the only way to change it.

mod activities;
mod attachments;
mod convert;
mod db;
mod engine;
mod error;
mod ideas;
mod model;
mod money;
mod notes;
mod overview;
mod search;
mod tasks;
mod trips;

#[cfg(test)]
mod tests;

pub use attachments::{is_local_absolute_path, is_web_address};
pub use db::{default_db_path, SCHEMA_VERSION};
pub use engine::{local_date, Clock, Engine, DEFAULT_IDEA_ID, DEFAULT_IDEA_TITLE};
pub use error::{Error, Result};
pub use model::*;
pub use money::{format_amount, parse_amount};
pub use overview::{DUE_SOON_DAYS, STALE_AFTER_DAYS};
