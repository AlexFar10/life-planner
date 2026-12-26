use chrono::NaiveDate;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, Row};

use crate::engine::{
    bump_last_move, clean_optional, clean_title, new_id, not_found, require_archived, touch, Engine, DEFAULT_IDEA_ID,
};
use crate::error::{Error, Result};
use crate::ideas::{require_idea, SUBTREE};
use crate::model::{SearchKind, Task, TaskFilter, TaskPatch};
use crate::search::reindex;

const TASK_COLUMNS: &str =
    "id, title, due_date, done_at, code_link, source, created_at, updated_at, archived_at, priority, report_category, \
     description";

fn task_from_row(row: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        due_date: row.get(2)?,
        done_at: row.get(3)?,
        code_link: row.get(4)?,
        idea_ids: Vec::new(),
        source: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        archived_at: row.get(8)?,
        priority: row.get(9)?,
        report_category: row.get(10)?,
        description: row.get(11)?,
    })
}

fn idea_ids_of(conn: &Connection, task_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT idea_id FROM task_idea WHERE task_id = ?1 ORDER BY rowid")?;
    let ids = stmt
        .query_map([task_id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(ids)
}

pub(crate) fn read_task(conn: &Connection, id: &str) -> Result<Task> {
    let sql = format!("SELECT {TASK_COLUMNS} FROM task WHERE id = ?1");
    let mut task = match conn.query_row(&sql, [id], task_from_row) {
        Ok(task) => task,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(not_found("task", id)),
        Err(e) => return Err(e.into()),
    };
    task.idea_ids = idea_ids_of(conn, id)?;
    Ok(task)
}

impl Engine {
    /// Adds a task linked to `idea_ids`; with none given it goes under the default idea.
    pub fn add_task(
        &mut self,
        title: &str,
        idea_ids: &[&str],
        due_date: Option<NaiveDate>,
        code_link: Option<&str>,
    ) -> Result<Task> {
        self.tx(|tx, cx| {
            let title = clean_title(title)?;
            let id = new_id();
            // `kind` is a column of older versions: it must hold one of their words, and nothing reads it.
            tx.execute(
                "INSERT INTO task (id, title, kind, due_date, code_link, source, created_at, updated_at)
                 VALUES (?1, ?2, 'admin', ?3, ?4, ?5, ?6, ?6)",
                params![id, title, due_date, clean_optional(code_link), cx.source, cx.now],
            )?;
            // Without an idea the task goes under the starting idea, unless that one was archived.
            let default_open: bool = tx
                .query_row(
                    "SELECT archived_at IS NULL FROM idea WHERE id = ?1",
                    params![DEFAULT_IDEA_ID],
                    |row| row.get(0),
                )
                .unwrap_or(false);
            let ideas: &[&str] = if !idea_ids.is_empty() {
                idea_ids
            } else if default_open {
                &[DEFAULT_IDEA_ID]
            } else {
                return Err(Error::LastIdeaLink);
            };
            for idea_id in ideas {
                require_idea(tx, idea_id)?;
                tx.execute(
                    "INSERT OR IGNORE INTO task_idea (task_id, idea_id) VALUES (?1, ?2)",
                    params![id, idea_id],
                )?;
            }
            reindex(tx, SearchKind::Task, &id)?;
            read_task(tx, &id)
        })
    }

    pub fn update_task(&mut self, id: &str, patch: TaskPatch) -> Result<Task> {
        self.tx(|tx, cx| {
            if let Some(title) = &patch.title {
                tx.execute(
                    "UPDATE task SET title = ?1 WHERE id = ?2",
                    params![clean_title(title)?, id],
                )?;
            }
            if let Some(description) = &patch.description {
                tx.execute(
                    "UPDATE task SET description = ?1 WHERE id = ?2",
                    params![description.trim(), id],
                )?;
            }
            if let Some(priority) = patch.priority {
                tx.execute("UPDATE task SET priority = ?1 WHERE id = ?2", params![priority, id])?;
            }
            if let Some(due) = patch.due_date {
                tx.execute("UPDATE task SET due_date = ?1 WHERE id = ?2", params![due, id])?;
            }
            if let Some(link) = &patch.code_link {
                tx.execute(
                    "UPDATE task SET code_link = ?1 WHERE id = ?2",
                    params![clean_optional(link.as_deref()), id],
                )?;
            }
            if let Some(category) = patch.report_category {
                tx.execute(
                    "UPDATE task SET report_category = ?1 WHERE id = ?2",
                    params![category, id],
                )?;
            }
            touch(tx, cx, "task", id)?;
            reindex(tx, SearchKind::Task, id)?;
            read_task(tx, id)
        })
    }

    pub fn get_task(&self, id: &str) -> Result<Task> {
        read_task(&self.conn, id)
    }

    /// Marks the task done now and counts it as movement on its ideas and their ancestors.
    /// Completing a task that is already done changes nothing.
    pub fn complete_task(&mut self, id: &str) -> Result<Task> {
        self.tx(|tx, cx| {
            let task = read_task(tx, id)?;
            if task.done_at.is_some() {
                return Ok(task);
            }
            tx.execute("UPDATE task SET done_at = ?1 WHERE id = ?2", params![cx.now, id])?;
            touch(tx, cx, "task", id)?;
            bump_last_move(tx, cx, &task.idea_ids)?;
            read_task(tx, id)
        })
    }

    pub fn reopen_task(&mut self, id: &str) -> Result<Task> {
        self.tx(|tx, cx| {
            tx.execute("UPDATE task SET done_at = NULL WHERE id = ?1", [id])?;
            touch(tx, cx, "task", id)?;
            read_task(tx, id)
        })
    }

    pub fn link_task(&mut self, task_id: &str, idea_id: &str) -> Result<Task> {
        self.tx(|tx, cx| {
            read_task(tx, task_id)?;
            require_idea(tx, idea_id)?;
            tx.execute(
                "INSERT OR IGNORE INTO task_idea (task_id, idea_id) VALUES (?1, ?2)",
                params![task_id, idea_id],
            )?;
            touch(tx, cx, "task", task_id)?;
            read_task(tx, task_id)
        })
    }

    /// Removes one link; the last remaining link cannot be removed.
    pub fn unlink_task(&mut self, task_id: &str, idea_id: &str) -> Result<Task> {
        self.tx(|tx, cx| {
            let task = read_task(tx, task_id)?;
            if !task.idea_ids.iter().any(|i| i == idea_id) {
                return Err(not_found("task_idea", idea_id));
            }
            if task.idea_ids.len() == 1 {
                return Err(Error::LastIdeaLink);
            }
            tx.execute(
                "DELETE FROM task_idea WHERE task_id = ?1 AND idea_id = ?2",
                params![task_id, idea_id],
            )?;
            touch(tx, cx, "task", task_id)?;
            read_task(tx, task_id)
        })
    }

    /// Hides the task from lists, search and Azi; nothing is deleted.
    pub fn archive_task(&mut self, id: &str) -> Result<Task> {
        self.tx(|tx, cx| {
            tx.execute(
                "UPDATE task SET archived_at = COALESCE(archived_at, ?1) WHERE id = ?2",
                params![cx.now, id],
            )?;
            touch(tx, cx, "task", id)?;
            reindex(tx, SearchKind::Task, id)?;
            read_task(tx, id)
        })
    }

    pub fn unarchive_task(&mut self, id: &str) -> Result<Task> {
        self.tx(|tx, cx| {
            tx.execute("UPDATE task SET archived_at = NULL WHERE id = ?1", [id])?;
            touch(tx, cx, "task", id)?;
            reindex(tx, SearchKind::Task, id)?;
            read_task(tx, id)
        })
    }

    /// Removes an archived task for good, with the note links that point at it.
    pub fn delete_task(&mut self, id: &str) -> Result<()> {
        self.tx(|tx, _| {
            require_archived(tx, "task", id)?;
            tx.execute(
                "DELETE FROM note_link WHERE target_kind = 'task' AND target_id = ?1",
                [id],
            )?;
            tx.execute("DELETE FROM task WHERE id = ?1", [id])?;
            reindex(tx, SearchKind::Task, id)
        })
    }

    /// Open tasks first by due date (undated last), then by priority, then by creation order.
    pub fn list_tasks(&self, filter: &TaskFilter) -> Result<Vec<Task>> {
        let mut sql = format!("SELECT {TASK_COLUMNS} FROM task WHERE 1 = 1");
        let mut args: Vec<Value> = Vec::new();
        if let Some(idea_id) = &filter.idea_id {
            sql.push_str(&format!(
                " AND id IN ({SUBTREE} SELECT task_id FROM task_idea WHERE idea_id IN (SELECT id FROM sub))"
            ));
            args.push(idea_id.clone().into());
        }
        if let Some(today) = filter.overdue_on {
            sql.push_str(" AND done_at IS NULL AND due_date < ?");
            args.push(today.format("%Y-%m-%d").to_string().into());
        }
        if !filter.include_archived {
            sql.push_str(" AND archived_at IS NULL");
        }
        match filter.done {
            Some(true) => sql.push_str(" AND done_at IS NOT NULL"),
            Some(false) => sql.push_str(" AND done_at IS NULL"),
            None => {}
        }
        sql.push_str(" ORDER BY (due_date IS NULL), due_date, CASE priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END, created_at, rowid");

        let mut stmt = self.conn.prepare(&sql)?;
        let mut tasks = stmt
            .query_map(params_from_iter(args), task_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for task in &mut tasks {
            task.idea_ids = idea_ids_of(&self.conn, &task.id)?;
        }
        Ok(tasks)
    }
}
