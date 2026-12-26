use chrono::{Duration, NaiveDate};
use rusqlite::params;

use crate::engine::{local_date, Engine};
use crate::error::{Error, Result};
use crate::model::{Deadline, DeadlineKind, IdeaActivity, IdeaState, TodayOverview};

/// How far ahead the today view looks for due dates.
pub const DUE_SOON_DAYS: i64 = 7;
/// An active idea with no movement for this many days (or more) is flagged stale.
pub const STALE_AFTER_DAYS: i64 = 30;

impl Engine {
    /// Open tasks' due dates and trip deadlines, from the past (overdue tasks, however old) up to
    /// `within_days` after `today`, by date. A trip deadline that has already passed is not listed,
    /// since a trip cannot be marked done.
    pub fn upcoming_deadlines(&self, today: NaiveDate, within_days: i64) -> Result<Vec<Deadline>> {
        let last_day = today + Duration::days(within_days);
        let mut out = Vec::new();

        let mut stmt = self.conn.prepare(
            "SELECT id, title, due_date FROM task WHERE archived_at IS NULL AND done_at IS NULL AND due_date IS NOT NULL AND due_date <= ?1",
        )?;
        let tasks = stmt
            .query_map(params![last_day], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<(String, String, NaiveDate)>>>()?;
        for (id, title, date) in tasks {
            out.push(Deadline {
                kind: DeadlineKind::Task,
                id,
                title,
                detail: String::new(),
                date,
                overdue: date < today,
            });
        }

        let mut stmt = self.conn.prepare(
            "SELECT id, title, deadline_label, deadline_date FROM trip WHERE archived_at IS NULL AND deadline_date >= ?1 AND deadline_date <= ?2",
        )?;
        let trips = stmt
            .query_map(params![today, last_day], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<(String, String, String, NaiveDate)>>>()?;
        for (id, title, detail, date) in trips {
            out.push(Deadline {
                kind: DeadlineKind::Trip,
                id,
                title,
                detail,
                date,
                overdue: false,
            });
        }

        out.sort_by(|a, b| {
            (a.date, a.kind != DeadlineKind::Task, &a.title, &a.id).cmp(&(
                b.date,
                b.kind != DeadlineKind::Task,
                &b.title,
                &b.id,
            ))
        });
        Ok(out)
    }

    /// What to look at today: what is due soon, which active ideas have gone quiet (the quietest first).
    pub fn today_overview(&self, today: NaiveDate) -> Result<TodayOverview> {
        let due_soon = self.upcoming_deadlines(today, DUE_SOON_DAYS)?;

        let mut ideas = Vec::new();
        for idea in self
            .list_ideas(false)?
            .into_iter()
            .filter(|i| i.state == IdeaState::Active)
        {
            let moved = local_date(&idea.last_move_at);
            let moved = moved.ok_or_else(|| Error::InvalidData(format!("bad last_move_at on idea {}", idea.id)))?;
            let days_since_move = (today - moved).num_days();
            ideas.push(IdeaActivity {
                stale: days_since_move >= STALE_AFTER_DAYS,
                days_since_move,
                idea,
            });
        }
        ideas.sort_by(|a, b| a.idea.last_move_at.cmp(&b.idea.last_move_at));

        Ok(TodayOverview { due_soon, ideas })
    }
}
