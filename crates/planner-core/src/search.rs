use rusqlite::{params, Connection, OptionalExtension};

use crate::engine::Engine;
use crate::error::Result;
use crate::model::{SearchHit, SearchKind};

const MAX_HITS: usize = 50;
const ALL_KINDS: [SearchKind; 3] = [SearchKind::Idea, SearchKind::Note, SearchKind::Task];

/// Brings the index entry of one row in line with the row: replaced when it exists and is not archived,
/// removed otherwise. Called inside the same transaction as every write that changes searchable text.
pub(crate) fn reindex(conn: &Connection, kind: SearchKind, id: &str) -> Result<()> {
    let sql = match kind {
        SearchKind::Idea => {
            "SELECT title, description || ' ' || next_step FROM idea WHERE id = ?1 AND archived_at IS NULL"
        }
        SearchKind::Note => {
            "SELECT title, body || COALESCE((SELECT char(10) || group_concat(label, ' ') FROM note_label
                                             WHERE note_id = note.id), '')
             FROM note WHERE id = ?1 AND archived_at IS NULL"
        }
        SearchKind::Task => "SELECT title, description || ' ' || COALESCE(code_link, '') FROM task WHERE id = ?1 AND archived_at IS NULL",
    };
    let doc: Option<(String, String)> = conn
        .query_row(sql, [id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    conn.execute(
        "DELETE FROM search_index WHERE kind = ?1 AND ref_id = ?2",
        params![kind, id],
    )?;
    if let Some((title, body)) = doc {
        conn.execute(
            "INSERT INTO search_index (kind, ref_id, title, body) VALUES (?1, ?2, ?3, ?4)",
            params![kind, id, title, body],
        )?;
    }
    Ok(())
}

/// Rebuilds the whole index from the tables.
pub(crate) fn rebuild(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM search_index", [])?;
    for (kind, table) in [
        (SearchKind::Idea, "idea"),
        (SearchKind::Note, "note"),
        (SearchKind::Task, "task"),
    ] {
        let mut stmt = conn.prepare(&format!("SELECT id FROM {table}"))?;
        let ids = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in ids {
            reindex(conn, kind, &id)?;
        }
    }
    Ok(())
}

/// Turns free text into an FTS5 query: every word must match, as a prefix. Punctuation is dropped, so
/// nothing a user types can be read as query syntax.
fn match_expression(query: &str) -> Option<String> {
    let words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

impl Engine {
    /// Full-text search over ideas, notes and tasks (archived ones excluded).
    /// Case and diacritics are ignored: "invatare" finds "învățare".
    pub fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        self.search_in(query, &ALL_KINDS, MAX_HITS)
    }

    /// [`Engine::search`] among some kinds only: every match, so a list can be narrowed by it.
    pub fn search_only(&self, query: &str, kinds: &[SearchKind]) -> Result<Vec<SearchHit>> {
        self.search_in(query, kinds, usize::MAX >> 1)
    }

    fn search_in(&self, query: &str, kinds: &[SearchKind], limit: usize) -> Result<Vec<SearchHit>> {
        let Some(expression) = match_expression(query) else {
            return Ok(Vec::new());
        };
        let kinds: Vec<String> = kinds.iter().map(|k| format!("'{}'", k.as_str())).collect();
        let mut stmt = self.conn.prepare(&format!(
            "SELECT search_index.kind, ref_id, search_index.title, snippet(search_index, -1, '«', '»', '…', 12)
             FROM search_index
             WHERE search_index MATCH ?1 AND search_index.kind IN ({}) ORDER BY rank LIMIT ?2",
            kinds.join(", ")
        ))?;
        let hits = stmt
            .query_map(params![expression, limit as i64], |row| {
                Ok(SearchHit {
                    kind: row.get(0)?,
                    id: row.get(1)?,
                    title: row.get(2)?,
                    snippet: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(hits)
    }
}
