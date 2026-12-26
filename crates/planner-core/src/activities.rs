//! What was done in a period and carries a report category: finished tasks, notes and trips.

use chrono::NaiveDate;
use rusqlite::params;

use crate::engine::Engine;
use crate::error::Result;
use crate::model::Activity;

impl Engine {
    /// Everything with a report category dated within `from..=to`, oldest first: tasks by the day they were
    /// finished (local time), notes by their date, trips by their first day. Archived ones are left out.
    pub fn list_activities(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Activity>> {
        let mut stmt = self.conn.prepare(
            "SELECT 'task', id, title, date(done_at, 'localtime'), report_category FROM task
              WHERE report_category IS NOT NULL AND done_at IS NOT NULL AND archived_at IS NULL
                AND date(done_at, 'localtime') BETWEEN ?1 AND ?2
             UNION ALL
             SELECT 'note', id, title, date, report_category FROM note
              WHERE report_category IS NOT NULL AND archived_at IS NULL AND date BETWEEN ?1 AND ?2
             UNION ALL
             SELECT 'trip', id, title, start_date, report_category FROM trip
              WHERE report_category IS NOT NULL AND start_date IS NOT NULL AND archived_at IS NULL
                AND start_date BETWEEN ?1 AND ?2
             ORDER BY 4, 3, 2",
        )?;
        let rows = stmt
            .query_map(params![from, to], |row| {
                let text: String = row.get(2)?;
                Ok(Activity {
                    kind: row.get(0)?,
                    id: row.get(1)?,
                    title: text.lines().next().unwrap_or("").trim().to_string(),
                    date: row.get(3)?,
                    category: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
