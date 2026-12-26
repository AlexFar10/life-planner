use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::engine::{bump_last_move, clean_title, new_id, not_found, require_archived, touch, Ctx, Engine};
use crate::error::{Error, Result};
use crate::model::{Idea, IdeaColor, IdeaLevel, IdeaPatch, IdeaState, SearchKind};
use crate::search::reindex;

const IDEA_COLUMNS: &str = "id, parent_id, title, description, state, next_step, last_move_at, archived_at, source, \
                            created_at, updated_at, color";

/// Opens a query with `sub(id)`: the idea given as the one parameter and everything below it, under extra
/// parents too.
pub(crate) const SUBTREE: &str = "WITH RECURSIVE edges(child, parent) AS (
         SELECT id, parent_id FROM idea WHERE parent_id IS NOT NULL
         UNION SELECT idea_id, parent_id FROM idea_extra_parent
     ),
     sub(id) AS (SELECT ? UNION SELECT e.child FROM edges e JOIN sub s ON e.parent = s.id)";

fn idea_from_row(row: &Row, level: IdeaLevel) -> rusqlite::Result<Idea> {
    Ok(Idea {
        id: row.get(0)?,
        parent_id: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        state: row.get(4)?,
        next_step: row.get(5)?,
        last_move_at: row.get(6)?,
        archived_at: row.get(7)?,
        level,
        source: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
        color: row.get(11)?,
    })
}

/// Number of ancestors of an idea along its longest chain, extra parents included (0 for a theme).
fn depth_of(conn: &Connection, id: &str) -> Result<usize> {
    let depth: Option<i64> = conn
        .query_row(
            "WITH RECURSIVE edges(child, parent) AS (
                 SELECT id, parent_id FROM idea WHERE parent_id IS NOT NULL
                 UNION SELECT idea_id, parent_id FROM idea_extra_parent
             ),
             chain(id, depth) AS (
                 SELECT id, 0 FROM idea WHERE id = ?1
                 UNION ALL
                 SELECT e.parent, c.depth + 1 FROM edges e JOIN chain c ON e.child = c.id
             )
             SELECT max(depth) FROM chain",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    depth.map(|d| d as usize).ok_or_else(|| not_found("idea", id))
}

/// Number of levels below an idea along its longest chain of children, extra parents included (0 for a leaf).
fn height_of(conn: &Connection, id: &str) -> Result<usize> {
    let height: Option<i64> = conn
        .query_row(
            "WITH RECURSIVE edges(child, parent) AS (
                 SELECT id, parent_id FROM idea WHERE parent_id IS NOT NULL
                 UNION SELECT idea_id, parent_id FROM idea_extra_parent
             ),
             below(id, depth) AS (
                 SELECT ?1, 0
                 UNION ALL
                 SELECT e.child, b.depth + 1 FROM edges e JOIN below b ON e.parent = b.id
             )
             SELECT max(depth) FROM below",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    Ok(height.unwrap_or(0) as usize)
}

pub(crate) fn read_idea(conn: &Connection, id: &str) -> Result<Idea> {
    let level = level_of(conn, id)?;
    let sql = format!("SELECT {IDEA_COLUMNS} FROM idea WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], |row| idea_from_row(row, level))?)
}

fn level_of(conn: &Connection, id: &str) -> Result<IdeaLevel> {
    let depth = depth_of(conn, id)?;
    IdeaLevel::from_depth(depth).ok_or_else(|| Error::InvalidData(format!("idea {id} is nested too deep")))
}

pub(crate) fn require_idea(conn: &Connection, id: &str) -> Result<()> {
    depth_of(conn, id).map(|_| ())
}

/// The color fewest themes have, in the order of [`IdeaColor::ALL`].
pub(crate) fn free_color(conn: &Connection) -> Result<IdeaColor> {
    let mut best = (i64::MAX, IdeaColor::ALL[0]);
    for color in IdeaColor::ALL {
        let used: i64 = conn.query_row("SELECT count(*) FROM idea WHERE color = ?1", [color], |r| r.get(0))?;
        if used < best.0 {
            best = (used, color);
        }
    }
    Ok(best.1)
}

fn insert_idea(conn: &Connection, cx: &Ctx, parent_id: Option<&str>, title: &str, description: &str) -> Result<String> {
    let title = clean_title(title)?;
    if let Some(parent) = parent_id {
        // The new idea sits one level below its parent and must still be a valid level.
        if IdeaLevel::from_depth(depth_of(conn, parent)? + 1).is_none() {
            return Err(Error::MaxDepth);
        }
    }
    let position: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM idea WHERE parent_id IS ?1",
        [parent_id],
        |row| row.get(0),
    )?;
    let color = match parent_id {
        None => Some(free_color(conn)?),
        Some(_) => None,
    };
    let id = new_id();
    conn.execute(
        "INSERT INTO idea (id, parent_id, position, title, description, last_move_at, source, created_at,
                           updated_at, color)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?6, ?6, ?8)",
        params![id, parent_id, position, title, description, cx.now, cx.source, color],
    )?;
    reindex(conn, SearchKind::Idea, &id)?;
    Ok(id)
}

impl Engine {
    /// Adds an idea under `parent_id`, or a new theme when `parent_id` is `None`.
    pub fn add_idea(&mut self, parent_id: Option<&str>, title: &str, description: &str) -> Result<Idea> {
        self.tx(|tx, cx| {
            let id = insert_idea(tx, cx, parent_id, title, description)?;
            read_idea(tx, &id)
        })
    }

    pub fn update_idea(&mut self, id: &str, patch: IdeaPatch) -> Result<Idea> {
        self.tx(|tx, cx| {
            if let Some(title) = &patch.title {
                tx.execute(
                    "UPDATE idea SET title = ?1 WHERE id = ?2",
                    params![clean_title(title)?, id],
                )?;
            }
            if let Some(description) = &patch.description {
                tx.execute(
                    "UPDATE idea SET description = ?1 WHERE id = ?2",
                    params![description, id],
                )?;
            }
            if let Some(color) = patch.color {
                tx.execute("UPDATE idea SET color = ?1 WHERE id = ?2", params![color, id])?;
            }
            touch(tx, cx, "idea", id)?;
            reindex(tx, SearchKind::Idea, id)?;
            read_idea(tx, id)
        })
    }

    pub fn get_idea(&self, id: &str) -> Result<Idea> {
        read_idea(&self.conn, id)
    }

    /// Ideas in tree order: each idea is followed by its descendants, siblings in creation order.
    pub fn list_ideas(&self, include_archived: bool) -> Result<Vec<Idea>> {
        let sql = format!("SELECT {IDEA_COLUMNS} FROM idea ORDER BY position, created_at, rowid");
        let mut stmt = self.conn.prepare(&sql)?;
        // Level is filled in below once the tree is walked; the placeholder never escapes.
        let all = stmt
            .query_map([], |row| idea_from_row(row, IdeaLevel::Theme))?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut children: HashMap<Option<String>, Vec<Idea>> = HashMap::new();
        for idea in all {
            children.entry(idea.parent_id.clone()).or_default().push(idea);
        }
        let mut out = Vec::new();
        walk(&mut children, None, 0, include_archived, &mut out);
        Ok(out)
    }

    /// Archives an idea and everything below it (the starting idea "General" too). Nothing is ever deleted.
    /// An idea below it that also sits under a parent that stays open is kept: that parent becomes its first
    /// one, and the link to the archived parent is kept as an extra one, so restoring shows it in both places.
    pub fn archive_idea(&mut self, id: &str) -> Result<Idea> {
        self.tx(|tx, cx| {
            require_idea(tx, id)?;
            keep_shared_descendants(tx, id)?;
            let ids = subtree_ids(tx, id)?;
            tx.execute(
                "WITH RECURSIVE sub(id) AS (
                     SELECT ?1 UNION ALL SELECT i.id FROM idea i JOIN sub s ON i.parent_id = s.id
                 )
                 UPDATE idea SET archived_at = ?2, updated_at = ?2 WHERE id IN (SELECT id FROM sub) AND archived_at IS NULL",
                params![id, cx.now],
            )?;
            touch(tx, cx, "idea", id)?;
            for sub_id in ids {
                reindex(tx, SearchKind::Idea, &sub_id)?;
            }
            read_idea(tx, id)
        })
    }

    /// Undoes [`Engine::archive_idea`]: brings back the idea and the descendants archived together with it
    /// (ones archived earlier, on their own, stay archived). The parent must not be archived.
    pub fn unarchive_idea(&mut self, id: &str) -> Result<Idea> {
        self.tx(|tx, cx| {
            let idea = read_idea(tx, id)?;
            let Some(stamp) = idea.archived_at.clone() else {
                return Ok(idea);
            };
            if let Some(parent) = &idea.parent_id {
                if read_idea(tx, parent)?.archived_at.is_some() {
                    return Err(Error::ParentArchived);
                }
            }
            let ids = subtree_ids(tx, id)?;
            tx.execute(
                "WITH RECURSIVE sub(id) AS (
                     SELECT ?1 UNION ALL SELECT i.id FROM idea i JOIN sub s ON i.parent_id = s.id
                 )
                 UPDATE idea SET archived_at = NULL WHERE id IN (SELECT id FROM sub) AND archived_at = ?2",
                params![id, stamp],
            )?;
            touch(tx, cx, "idea", id)?;
            for sub_id in ids {
                reindex(tx, SearchKind::Idea, &sub_id)?;
            }
            read_idea(tx, id)
        })
    }

    /// Creates two or more child ideas under `parent_id`, in the order given, all or none.
    /// Blank titles are an error; the number of children is not limited (only the three levels are).
    pub fn split_idea<S: AsRef<str>>(&mut self, parent_id: &str, titles: &[S]) -> Result<Vec<Idea>> {
        if titles.len() < 2 {
            return Err(Error::InvalidInput("a split needs at least two titles".to_string()));
        }
        self.tx(|tx, cx| {
            let mut ids = Vec::with_capacity(titles.len());
            for title in titles {
                ids.push(insert_idea(tx, cx, Some(parent_id), title.as_ref(), "")?);
            }
            ids.iter().map(|id| read_idea(tx, id)).collect()
        })
    }

    pub fn set_state(&mut self, id: &str, state: IdeaState) -> Result<Idea> {
        self.tx(|tx, cx| {
            tx.execute("UPDATE idea SET state = ?1 WHERE id = ?2", params![state, id])?;
            touch(tx, cx, "idea", id)?;
            read_idea(tx, id)
        })
    }

    pub fn set_next_step(&mut self, id: &str, next_step: &str) -> Result<Idea> {
        self.tx(|tx, cx| {
            tx.execute(
                "UPDATE idea SET next_step = ?1 WHERE id = ?2",
                params![next_step.trim(), id],
            )?;
            touch(tx, cx, "idea", id)?;
            reindex(tx, SearchKind::Idea, id)?;
            read_idea(tx, id)
        })
    }

    /// The next step was taken: the field is emptied, waiting for the one after it, and the idea has moved.
    pub fn finish_next_step(&mut self, id: &str) -> Result<Idea> {
        self.tx(|tx, cx| {
            require_idea(tx, id)?;
            tx.execute("UPDATE idea SET next_step = '' WHERE id = ?1", [id])?;
            touch(tx, cx, "idea", id)?;
            bump_last_move(tx, cx, &[id.to_string()])?;
            reindex(tx, SearchKind::Idea, id)?;
            read_idea(tx, id)
        })
    }

    /// Removes an archived idea with everything below it. Its notes stay, only no longer linked to it.
    /// Refused while a task would be left without any idea (delete or move those tasks first).
    pub fn delete_idea(&mut self, id: &str) -> Result<()> {
        self.tx(|tx, _| {
            require_archived(tx, "idea", id)?;
            let ids = subtree_ids(tx, id)?;
            let inside = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            let orphans: i64 = tx.query_row(
                &format!(
                    "SELECT COUNT(DISTINCT task_id) FROM task_idea WHERE idea_id IN ({inside}) AND task_id NOT IN
                         (SELECT task_id FROM task_idea WHERE idea_id NOT IN ({inside}))"
                ),
                rusqlite::params_from_iter(ids.iter().chain(ids.iter())),
                |row| row.get(0),
            )?;
            if orphans > 0 {
                return Err(Error::IdeaHasTasks);
            }
            for idea in ids.iter().rev() {
                tx.execute(
                    "DELETE FROM note_link WHERE target_kind = 'idea' AND target_id = ?1",
                    [idea],
                )?;
                tx.execute("DELETE FROM task_idea WHERE idea_id = ?1", [idea])?;
                tx.execute("DELETE FROM idea WHERE id = ?1", [idea])?;
                reindex(tx, SearchKind::Idea, idea)?;
            }
            Ok(())
        })
    }
}

fn walk(
    children: &mut HashMap<Option<String>, Vec<Idea>>,
    parent: Option<String>,
    depth: usize,
    include_archived: bool,
    out: &mut Vec<Idea>,
) {
    let Some(level) = IdeaLevel::from_depth(depth) else {
        return;
    };
    for mut idea in children.remove(&parent).unwrap_or_default() {
        if idea.archived_at.is_some() && !include_archived {
            continue;
        }
        idea.level = level;
        let id = idea.id.clone();
        out.push(idea);
        walk(children, Some(id), depth + 1, include_archived, out);
    }
}

/// Before `id` is archived: moves every descendant that has another open parent outside the archived branch
/// under that parent. The links stay the same; only which one is the first parent changes.
fn keep_shared_descendants(conn: &Connection, id: &str) -> Result<()> {
    loop {
        // The branch is read again after each move: a moved idea takes what is below it along.
        let shared: Option<(String, String, String)> = conn
            .query_row(
                "WITH RECURSIVE sub(id) AS (
                     SELECT ?1 UNION ALL SELECT i.id FROM idea i JOIN sub s ON i.parent_id = s.id
                 )
                 SELECT x.idea_id, i.parent_id, x.parent_id
                 FROM idea_extra_parent x
                 JOIN idea i ON i.id = x.idea_id
                 JOIN idea p ON p.id = x.parent_id
                 WHERE x.idea_id <> ?1 AND i.archived_at IS NULL AND p.archived_at IS NULL
                   AND x.idea_id IN (SELECT id FROM sub) AND x.parent_id NOT IN (SELECT id FROM sub)
                 ORDER BY x.rowid LIMIT 1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((idea, old_parent, new_parent)) = shared else {
            return Ok(());
        };
        conn.execute(
            "DELETE FROM idea_extra_parent WHERE idea_id = ?1 AND parent_id = ?2",
            params![idea, new_parent],
        )?;
        conn.execute(
            "UPDATE idea SET parent_id = ?2 WHERE id = ?1",
            params![idea, new_parent],
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO idea_extra_parent (idea_id, parent_id) VALUES (?1, ?2)",
            params![idea, old_parent],
        )?;
    }
}

/// The idea and all of its descendants.
fn subtree_ids(conn: &Connection, id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE sub(id) AS (
             SELECT ?1 UNION ALL SELECT i.id FROM idea i JOIN sub s ON i.parent_id = s.id
         )
         SELECT id FROM sub",
    )?;
    let ids = stmt
        .query_map([id], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

impl Engine {
    /// Puts `idea_id` under one more parent. The same idea then shows under each parent, with the same
    /// children, notes and tasks. Refused when it would make a loop, repeat a parent, or push any chain
    /// below three levels.
    pub fn link_idea_parent(&mut self, idea_id: &str, parent_id: &str) -> Result<()> {
        self.tx(|tx, cx| {
            let idea = read_idea(tx, idea_id)?;
            require_idea(tx, parent_id)?;
            if idea_id == parent_id {
                return Err(Error::IdeaLoop);
            }
            if idea.parent_id.as_deref() == Some(parent_id) {
                return Err(Error::AlreadyUnderParent);
            }
            // A loop: the new parent is the idea itself or something below it.
            let below: bool = tx.query_row(
                "WITH RECURSIVE edges(child, parent) AS (
                     SELECT id, parent_id FROM idea WHERE parent_id IS NOT NULL
                     UNION SELECT idea_id, parent_id FROM idea_extra_parent
                 ),
                 below(id) AS (SELECT ?1 UNION SELECT e.child FROM edges e JOIN below b ON e.parent = b.id)
                 SELECT EXISTS (SELECT 1 FROM below WHERE id = ?2)",
                params![idea_id, parent_id],
                |row| row.get(0),
            )?;
            if below {
                return Err(Error::IdeaLoop);
            }
            // Depth of the new parent + the idea + what hangs below it must fit in three levels.
            if depth_of(tx, parent_id)? + 1 + height_of(tx, idea_id)? > 2 {
                return Err(Error::MaxDepth);
            }
            let added = tx.execute(
                "INSERT OR IGNORE INTO idea_extra_parent (idea_id, parent_id) VALUES (?1, ?2)",
                params![idea_id, parent_id],
            )?;
            if added == 0 {
                return Err(Error::AlreadyUnderParent);
            }
            touch(tx, cx, "idea", idea_id)?;
            Ok(())
        })
    }

    /// Takes an extra parent away. The first parent (`parent_id` of the idea) is not removed here.
    pub fn unlink_idea_parent(&mut self, idea_id: &str, parent_id: &str) -> Result<()> {
        self.tx(|tx, cx| {
            let removed = tx.execute(
                "DELETE FROM idea_extra_parent WHERE idea_id = ?1 AND parent_id = ?2",
                params![idea_id, parent_id],
            )?;
            if removed == 0 {
                return Err(not_found("idea_parent", parent_id));
            }
            touch(tx, cx, "idea", idea_id)?;
            Ok(())
        })
    }

    /// Every extra parent link as (idea, parent), oldest first.
    pub fn list_idea_links(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT idea_id, parent_id FROM idea_extra_parent ORDER BY rowid")?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
