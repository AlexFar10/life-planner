use rusqlite::{params, Connection, Row};

use crate::engine::{bump_last_move, new_id, not_found, Engine};
use crate::error::{Error, Result};
use crate::ideas::require_idea;
use crate::model::{Attachment, AttachmentKind, AttachmentTarget, LinkKind};
use crate::notes::read_note;

const COLUMNS: &str = "id, target_kind, target_id, kind, title, location, source, created_at, updated_at";

fn from_row(row: &Row) -> rusqlite::Result<Attachment> {
    Ok(Attachment {
        id: row.get(0)?,
        target_kind: row.get(1)?,
        target_id: row.get(2)?,
        kind: row.get(3)?,
        title: row.get(4)?,
        location: row.get(5)?,
        source: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn read(conn: &Connection, id: &str) -> Result<Attachment> {
    let sql = format!("SELECT {COLUMNS} FROM attachment WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], from_row)?)
}

/// The ideas that move when something is attached: the idea itself, or the ideas of the note.
fn owner_ideas(conn: &Connection, target: AttachmentTarget, id: &str) -> Result<Vec<String>> {
    match target {
        AttachmentTarget::Idea => {
            require_idea(conn, id)?;
            Ok(vec![id.to_string()])
        }
        AttachmentTarget::Note => {
            let links = read_note(conn, id)?.links;
            let ideas = links.into_iter().filter(|l| l.target_kind == LinkKind::Idea);
            Ok(ideas.map(|l| l.target_id).collect())
        }
    }
}

/// A web address for a link; anything else is refused so that a link never opens a program or a local file.
pub fn is_web_address(text: &str) -> bool {
    let t = text.trim().to_ascii_lowercase();
    (t.starts_with("https://") || t.starts_with("http://")) && t.len() > "https://".len()
}

/// An absolute path on a local disk. Relative paths, UNC/network shares (`\\host\x`, `//host/x`) and device
/// paths are refused, so that nothing here ever reaches out to another machine.
pub fn is_local_absolute_path(text: &str) -> bool {
    let t = text.trim();
    let mut lead = t.chars();
    // Two separators of either kind at the start: a network share or a device path.
    if matches!(lead.next(), Some('/' | '\\')) && matches!(lead.next(), Some('/' | '\\')) {
        return false;
    }
    // A colon is only allowed as the drive letter's ("C:\"): no alternate data streams, no schemes.
    if t.char_indices().any(|(i, ch)| ch == ':' && i != 1) {
        return false;
    }
    std::path::Path::new(t).is_absolute()
}

/// The last part of a path, or the host of a link: what a title defaults to.
fn default_title(kind: AttachmentKind, location: &str) -> String {
    let location = location.trim().trim_end_matches(['/', '\\']);
    match kind {
        AttachmentKind::File => location.rsplit(['/', '\\']).next().unwrap_or(location).to_string(),
        AttachmentKind::Link => location
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or(location)
            .to_string(),
    }
}

impl Engine {
    /// Attaches a file (by path only) or a link to an idea or a note. An empty
    /// `title` becomes the file name or the host. Attaching moves the idea.
    pub fn add_attachment(
        &mut self,
        target: AttachmentTarget,
        target_id: &str,
        kind: AttachmentKind,
        title: &str,
        location: &str,
    ) -> Result<Attachment> {
        self.tx(|tx, cx| {
            let location = location.trim();
            if location.is_empty() {
                return Err(Error::InvalidInput("a path or an address is needed".to_string()));
            }
            if kind == AttachmentKind::File && !is_local_absolute_path(location) {
                return Err(Error::NotALocalPath);
            }
            if kind == AttachmentKind::Link && !is_web_address(location) {
                return Err(Error::InvalidInput(
                    "a link must start with http:// or https://".to_string(),
                ));
            }
            let title = match title.trim() {
                "" => default_title(kind, location),
                t => t.to_string(),
            };
            if title.is_empty() {
                return Err(Error::EmptyTitle);
            }
            let ideas = owner_ideas(tx, target, target_id)?;
            let id = new_id();
            tx.execute(
                &format!("INSERT INTO attachment ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)"),
                params![id, target, target_id, kind, title, location, cx.source, cx.now],
            )?;
            bump_last_move(tx, cx, &ideas)?;
            read(tx, &id)
        })
    }

    /// Oldest first, so a list keeps the order things were attached in.
    pub fn list_attachments(&self, target: AttachmentTarget, target_id: &str) -> Result<Vec<Attachment>> {
        let sql = format!(
            "SELECT {COLUMNS} FROM attachment WHERE target_kind = ?1 AND target_id = ?2 ORDER BY created_at, rowid"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![target, target_id], from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Removes the reference only; the file on disk is never touched.
    pub fn delete_attachment(&mut self, id: &str) -> Result<()> {
        self.tx(
            |tx, _| match tx.execute("DELETE FROM attachment WHERE id = ?1", [id])? {
                0 => Err(not_found("attachment", id)),
                _ => Ok(()),
            },
        )
    }
}
