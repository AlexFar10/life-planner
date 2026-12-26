use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection};

use crate::engine::{bump_last_move, clean_title, local_date, new_id, not_found, require_archived, touch, Ctx, Engine};
use crate::error::{Error, Result};
use crate::ideas::{require_idea, SUBTREE};
use crate::model::{LabelChange, LinkKind, NewNote, Note, NoteFilter, NoteLabel, NoteLink, NotePatch, SearchKind};
use crate::search::reindex;

const NOTE_COLUMNS: &str = "id, title, body, archived_at, source, created_at, updated_at, date, \
                            report_category";

fn note_from_row(row: &rusqlite::Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        links: Vec::new(),
        archived_at: row.get(3)?,
        source: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        date: row.get(7)?,
        report_category: row.get(8)?,
        labels: Vec::new(),
    })
}

/// Title of whatever a link points at, or `None` when it is gone.
fn target_title(conn: &Connection, kind: LinkKind, id: &str) -> Result<Option<String>> {
    let sql = match kind {
        LinkKind::Idea => "SELECT title FROM idea WHERE id = ?1",
        LinkKind::Task => "SELECT title FROM task WHERE id = ?1",
        LinkKind::Trip => "SELECT title FROM trip WHERE id = ?1",
        LinkKind::Note => "SELECT title FROM note WHERE id = ?1",
    };
    match conn.query_row(sql, [id], |row| row.get(0)) {
        Ok(title) => Ok(Some(title)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn links_of(conn: &Connection, note_id: &str) -> Result<Vec<NoteLink>> {
    let mut stmt =
        conn.prepare_cached("SELECT target_kind, target_id, auto FROM note_link WHERE note_id = ?1 ORDER BY rowid")?;
    let rows = stmt
        .query_map([note_id], |row| {
            Ok((
                row.get::<_, LinkKind>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, bool>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(target_kind, target_id, auto)| {
            let target_title = target_title(conn, target_kind, &target_id)?;
            Ok(NoteLink {
                target_kind,
                target_id,
                target_title,
                auto,
            })
        })
        .collect()
}

fn labels_of(conn: &Connection, note_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT label FROM note_label WHERE note_id = ?1 ORDER BY rowid")?;
    let labels = stmt.query_map([note_id], |row| row.get(0))?;
    Ok(labels.collect::<rusqlite::Result<_>>()?)
}

/// The user's labels, the most used first, then the newest.
fn all_labels(conn: &Connection) -> Result<Vec<NoteLabel>> {
    let mut stmt = conn.prepare_cached(
        "SELECT name, (SELECT count(*) FROM note_label l JOIN note n ON n.id = l.note_id
                       WHERE l.label = name AND n.archived_at IS NULL) AS notes
         FROM label ORDER BY notes DESC, label.rowid DESC",
    )?;
    let labels = stmt.query_map([], |row| {
        Ok(NoteLabel {
            name: row.get(0)?,
            notes: row.get::<_, i64>(1)? as usize,
        })
    })?;
    Ok(labels.collect::<rusqlite::Result<_>>()?)
}

fn tidy(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The label of the list that is the same word, whatever the case: "Articol" is "articol".
fn existing_label(conn: &Connection, label: &str) -> Result<Option<String>> {
    let wanted = label.to_lowercase();
    let same = |l: &NoteLabel| l.name.to_lowercase() == wanted;
    Ok(all_labels(conn)?.into_iter().find(same).map(|l| l.name))
}

/// Replaces the labels of a note. Spaces are tidied, empty ones and doubles are left out, one that is already in
/// the list keeps its spelling, and a new one joins the list.
fn set_labels(conn: &Connection, note_id: &str, wanted: &[String]) -> Result<()> {
    conn.execute("DELETE FROM note_label WHERE note_id = ?1", [note_id])?;
    for label in wanted.iter().map(|l| tidy(l)).filter(|l| !l.is_empty()) {
        let label = match existing_label(conn, &label)? {
            Some(label) => label,
            None => {
                conn.execute("INSERT INTO label (name) VALUES (?1)", [&label])?;
                label
            }
        };
        conn.execute(
            "INSERT OR IGNORE INTO note_label (note_id, label) VALUES (?1, ?2)",
            params![note_id, label],
        )?;
    }
    Ok(())
}

/// The notes that carry a label, archived ones too.
fn notes_with(conn: &Connection, label: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT note_id FROM note_label WHERE label = ?1")?;
    let ids = stmt.query_map([label], |row| row.get(0))?;
    Ok(ids.collect::<rusqlite::Result<_>>()?)
}

fn change_label(conn: &Connection, change: &LabelChange) -> Result<()> {
    let free = |name: &str, but: &str| match existing_label(conn, name)? {
        Some(other) if other != but => Err(Error::LabelExists),
        _ => Ok(()),
    };
    let touched = match change {
        LabelChange::Add(name) => {
            let name = clean_title(&tidy(name))?;
            free(&name, "")?;
            conn.execute("INSERT INTO label (name) VALUES (?1)", [name])?;
            Vec::new()
        }
        LabelChange::Rename { from, to } => {
            let to = clean_title(&tidy(to))?;
            free(&to, from)?;
            let notes = notes_with(conn, from)?;
            if conn.execute("UPDATE label SET name = ?1 WHERE name = ?2", params![to, from])? == 0 {
                return Err(not_found("label", from));
            }
            notes
        }
        LabelChange::Delete(name) => {
            let notes = notes_with(conn, name)?;
            if conn.execute("DELETE FROM label WHERE name = ?1", [name])? == 0 {
                return Err(not_found("label", name));
            }
            notes
        }
    };
    for note in touched {
        reindex(conn, SearchKind::Note, &note)?;
    }
    Ok(())
}

pub(crate) fn read_note(conn: &Connection, id: &str) -> Result<Note> {
    let sql = format!("SELECT {NOTE_COLUMNS} FROM note WHERE id = ?1");
    let mut note = match conn.query_row(&sql, [id], note_from_row) {
        Ok(note) => note,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(not_found("note", id)),
        Err(e) => return Err(e.into()),
    };
    note.links = links_of(conn, id)?;
    note.labels = labels_of(conn, id)?;
    Ok(note)
}

/// The distinct titles written as `[[title]]` in `body`, in order of first appearance.
fn wiki_titles(body: &str) -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else { break };
        let title = after[..end].trim();
        if !title.is_empty()
            && !title.contains("[[")
            && !titles.iter().any(|t| t.to_lowercase() == title.to_lowercase())
        {
            titles.push(title.to_string());
        }
        rest = &after[end + 2..];
    }
    titles
}

/// Replaces the note's automatic links with the ones its body currently asks for. Each `[[title]]` is
/// matched once, case-insensitively and by exact title, against ideas, then other notes
/// (archived ones are skipped); the first match wins. Titles that match nothing are not linked.
/// Links made by hand are never touched.
fn resolve_links(conn: &Connection, note_id: &str, body: &str) -> Result<()> {
    conn.execute("DELETE FROM note_link WHERE note_id = ?1 AND auto = 1", [note_id])?;
    let titles = wiki_titles(body);
    if titles.is_empty() {
        return Ok(());
    }
    let mut candidates: Vec<(LinkKind, String, String)> = Vec::new();
    for (kind, sql) in [
        (
            LinkKind::Idea,
            "SELECT id, title FROM idea WHERE archived_at IS NULL ORDER BY created_at, rowid",
        ),
        (
            LinkKind::Note,
            "SELECT id, title FROM note WHERE archived_at IS NULL AND id <> ?1 ORDER BY created_at, rowid",
        ),
    ] {
        let mut stmt = conn.prepare(sql)?;
        let map = |row: &rusqlite::Row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?));
        let rows = if kind == LinkKind::Note {
            stmt.query_map([note_id], map)?
        } else {
            stmt.query_map([], map)?
        }
        .collect::<rusqlite::Result<Vec<_>>>()?;
        candidates.extend(rows.into_iter().map(|(id, title)| (kind, id, title.to_lowercase())));
    }
    for title in titles {
        let wanted = title.to_lowercase();
        if let Some((kind, id, _)) = candidates.iter().find(|(_, _, t)| *t == wanted) {
            conn.execute(
                "INSERT OR IGNORE INTO note_link (note_id, target_kind, target_id, auto) VALUES (?1, ?2, ?3, 1)",
                params![note_id, kind, id],
            )?;
        }
    }
    Ok(())
}

/// Marks the note as changed now.
fn touch_note(conn: &Connection, cx: &Ctx, id: &str) -> Result<()> {
    touch(conn, cx, "note", id)
}

impl Engine {
    /// A plain note that belongs to no idea yet.
    pub fn add_note(&mut self, title: &str, body: &str) -> Result<Note> {
        self.create_note(NewNote {
            title: title.to_string(),
            body: body.to_string(),
            ..Default::default()
        })
    }

    /// Adds a note linked to its ideas, which counts as movement on them.
    pub fn create_note(&mut self, new: NewNote) -> Result<Note> {
        self.tx(|tx, cx| {
            let title = clean_title(&new.title)?;
            let id = new_id();
            let date = match new.date.or_else(|| local_date(&cx.now)) {
                Some(date) => date,
                None => return Err(Error::InvalidData(format!("bad clock value {}", cx.now))),
            };
            tx.execute(
                "INSERT INTO note (id, title, body, date, source, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![
                    id,
                    title,
                    new.body,
                    date,
                    cx.source,
                    cx.now
                ],
            )?;
            for idea in &new.idea_ids {
                require_idea(tx, idea)?;
                tx.execute(
                    "INSERT OR IGNORE INTO note_link (note_id, target_kind, target_id, auto) VALUES (?1, 'idea', ?2, 0)",
                    params![id, idea],
                )?;
            }
            set_labels(tx, &id, &new.labels)?;
            bump_last_move(tx, cx, &new.idea_ids)?;
            resolve_links(tx, &id, &new.body)?;
            reindex(tx, SearchKind::Note, &id)?;
            read_note(tx, &id)
        })
    }

    /// Saving re-resolves the `[[title]]` links from the body as it is now.
    pub fn update_note(&mut self, id: &str, patch: NotePatch) -> Result<Note> {
        self.tx(|tx, cx| {
            if let Some(title) = &patch.title {
                tx.execute(
                    "UPDATE note SET title = ?1 WHERE id = ?2",
                    params![clean_title(title)?, id],
                )?;
            }
            if let Some(body) = &patch.body {
                tx.execute("UPDATE note SET body = ?1 WHERE id = ?2", params![body, id])?;
            }
            if let Some(labels) = &patch.labels {
                read_note(tx, id)?;
                set_labels(tx, id, labels)?;
            }
            if let Some(date) = patch.date {
                tx.execute("UPDATE note SET date = ?1 WHERE id = ?2", params![date, id])?;
            }
            if let Some(category) = patch.report_category {
                tx.execute(
                    "UPDATE note SET report_category = ?1 WHERE id = ?2",
                    params![category, id],
                )?;
            }
            touch_note(tx, cx, id)?;
            let note = read_note(tx, id)?;
            resolve_links(tx, id, &note.body)?;
            reindex(tx, SearchKind::Note, id)?;
            read_note(tx, id)
        })
    }

    pub fn get_note(&self, id: &str) -> Result<Note> {
        read_note(&self.conn, id)
    }

    /// The user's labels, the most used first, then the newest.
    pub fn note_labels(&self) -> Result<Vec<NoteLabel>> {
        all_labels(&self.conn)
    }

    /// Changes the list of labels, and with it every note that carries them: all of the changes or none.
    pub fn change_labels(&mut self, changes: &[LabelChange]) -> Result<()> {
        self.tx(|tx, _| changes.iter().try_for_each(|change| change_label(tx, change)))
    }

    /// Links by hand to an idea, a task or another note. Linking to an idea moves it.
    pub fn link_note(&mut self, note_id: &str, kind: LinkKind, target_id: &str) -> Result<Note> {
        self.tx(|tx, cx| {
            read_note(tx, note_id)?;
            match kind {
                LinkKind::Idea => require_idea(tx, target_id)?,
                LinkKind::Note if target_id == note_id => {
                    return Err(Error::InvalidInput("a note cannot be linked to itself".to_string()));
                }
                LinkKind::Note | LinkKind::Task => {
                    if target_title(tx, kind, target_id)?.is_none() {
                        return Err(not_found(kind.table(), target_id));
                    }
                }
                LinkKind::Trip => {
                    return Err(Error::InvalidInput(
                        "notes can be linked by hand to ideas, notes and tasks".to_string(),
                    ))
                }
            }
            // A hand-made link replaces an automatic one for the same target.
            tx.execute(
                "INSERT INTO note_link (note_id, target_kind, target_id, auto) VALUES (?1, ?2, ?3, 0)
                 ON CONFLICT (note_id, target_kind, target_id) DO UPDATE SET auto = 0",
                params![note_id, kind, target_id],
            )?;
            if kind == LinkKind::Idea {
                bump_last_move(tx, cx, &[target_id.to_string()])?;
            }
            touch_note(tx, cx, note_id)?;
            read_note(tx, note_id)
        })
    }

    pub fn unlink_note(&mut self, note_id: &str, kind: LinkKind, target_id: &str) -> Result<Note> {
        self.tx(|tx, cx| {
            read_note(tx, note_id)?;
            let removed = tx.execute(
                "DELETE FROM note_link WHERE note_id = ?1 AND target_kind = ?2 AND target_id = ?3",
                params![note_id, kind, target_id],
            )?;
            if removed == 0 {
                return Err(not_found("note_link", target_id));
            }
            touch_note(tx, cx, note_id)?;
            read_note(tx, note_id)
        })
    }

    /// The latest day first, then the most recently changed.
    pub fn list_notes(&self, filter: &NoteFilter) -> Result<Vec<Note>> {
        let mut sql = format!("SELECT {NOTE_COLUMNS} FROM note n WHERE 1 = 1");
        let mut args: Vec<Value> = Vec::new();
        if !filter.include_archived {
            sql.push_str(" AND n.archived_at IS NULL");
        }
        if let Some((kind, id)) = &filter.linked_to {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM note_link l WHERE l.note_id = n.id AND l.target_kind = ? AND l.target_id = ?)",
            );
            args.push(kind.as_str().to_string().into());
            args.push(id.clone().into());
        }
        if let Some(idea) = &filter.idea_id {
            sql.push_str(&format!(
                " AND n.id IN ({SUBTREE} SELECT note_id FROM note_link
                               WHERE target_kind = 'idea' AND target_id IN (SELECT id FROM sub))"
            ));
            args.push(idea.clone().into());
        }
        sql.push_str(" ORDER BY n.date DESC, n.updated_at DESC, n.rowid DESC");
        let mut stmt = self.conn.prepare(&sql)?;
        let mut notes = stmt
            .query_map(params_from_iter(args), note_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for note in &mut notes {
            note.links = links_of(&self.conn, &note.id)?;
            note.labels = labels_of(&self.conn, &note.id)?;
        }
        if let Some(label) = &filter.label {
            // Compared here because SQLite only folds the case of plain Latin letters.
            let label = label.trim().to_lowercase();
            notes.retain(|n| n.labels.iter().any(|l| l.to_lowercase() == label));
        }
        Ok(notes)
    }

    /// Hides the note from lists, search and link resolution; nothing is deleted.
    pub fn archive_note(&mut self, id: &str) -> Result<Note> {
        self.tx(|tx, cx| {
            tx.execute(
                "UPDATE note SET archived_at = COALESCE(archived_at, ?1) WHERE id = ?2",
                params![cx.now, id],
            )?;
            touch_note(tx, cx, id)?;
            reindex(tx, SearchKind::Note, id)?;
            read_note(tx, id)
        })
    }

    pub fn unarchive_note(&mut self, id: &str) -> Result<Note> {
        self.tx(|tx, cx| {
            tx.execute("UPDATE note SET archived_at = NULL WHERE id = ?1", [id])?;
            touch_note(tx, cx, id)?;
            reindex(tx, SearchKind::Note, id)?;
            read_note(tx, id)
        })
    }

    /// Removes an archived note, its own links and the links other notes have to it.
    pub fn delete_note(&mut self, id: &str) -> Result<()> {
        self.tx(|tx, _| {
            require_archived(tx, "note", id)?;
            tx.execute(
                "DELETE FROM note_link WHERE target_kind = 'note' AND target_id = ?1",
                [id],
            )?;
            tx.execute("DELETE FROM note WHERE id = ?1", [id])?;
            reindex(tx, SearchKind::Note, id)
        })
    }
}

impl LinkKind {
    /// The table a link of this kind points into.
    fn table(self) -> &'static str {
        self.as_str()
    }
}
