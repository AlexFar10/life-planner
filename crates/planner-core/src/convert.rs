//! The one-time copy of articles, experiments and journal entries into notes (migration 0016). Ids are kept, so
//! links and attachments still find what they point at. The labels are the ones the Romanian app showed for the
//! old fields: they become plain text of the user's notes.

use rusqlite::{params, Row, Transaction};

use crate::engine::local_date;
use crate::error::Result;
use crate::ideas::free_color;

/// The longest title made from the first line of a journal entry.
const TITLE_CHARS: usize = 80;

/// What a copied note keeps of its old row besides title and text.
struct Kept {
    id: String,
    date: String,
    archived_at: Option<String>,
    source: String,
    created_at: String,
    updated_at: String,
    report_category: Option<String>,
}

/// Gives every theme a color, in the order they were added, those still open first.
pub(crate) fn color_themes(tx: &Transaction) -> Result<()> {
    let mut stmt = tx.prepare(
        "SELECT id FROM idea WHERE parent_id IS NULL ORDER BY archived_at IS NOT NULL, position, created_at, rowid",
    )?;
    let themes = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in themes {
        tx.execute("UPDATE idea SET color = ?1 WHERE id = ?2", params![free_color(tx)?, id])?;
    }
    Ok(())
}

pub(crate) fn everything_to_notes(tx: &Transaction) -> Result<()> {
    date_old_notes(tx)?;
    articles(tx)?;
    experiments(tx)?;
    journal(tx)?;
    // Links to what was copied now lead to the note; one the note already had is not doubled.
    tx.execute_batch(
        "UPDATE OR IGNORE note_link SET target_kind = 'note' WHERE target_kind IN ('article', 'journal_entry');
         DELETE FROM note_link WHERE target_kind IN ('article', 'journal_entry');",
    )?;
    Ok(())
}

fn day_of(stamp: &str) -> String {
    local_date(stamp).map_or_else(|| stamp.chars().take(10).collect(), |d| d.to_string())
}

fn date_old_notes(tx: &Transaction) -> Result<()> {
    let mut stmt = tx.prepare("SELECT id, created_at FROM note")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, created_at) in rows {
        tx.execute(
            "UPDATE note SET date = ?1 WHERE id = ?2",
            params![day_of(&created_at), id],
        )?;
    }
    Ok(())
}

fn insert(tx: &Transaction, label: Option<&str>, title: &str, body: &str, k: &Kept) -> Result<()> {
    tx.execute(
        "INSERT INTO note (id, title, body, date, report_category, archived_at, source, created_at,
                           updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            k.id,
            title,
            body.trim(),
            k.date,
            k.report_category,
            k.archived_at,
            k.source,
            k.created_at,
            k.updated_at
        ],
    )?;
    if let Some(label) = label {
        tx.execute("INSERT OR IGNORE INTO label (name) VALUES (?1)", [label])?;
        tx.execute(
            "INSERT INTO note_label (note_id, label) VALUES (?1, ?2)",
            params![k.id, label],
        )?;
    }
    Ok(())
}

/// Lines first, then a heading for every field that holds text.
fn body(lines: &[String], fields: &[(&str, String)]) -> String {
    let mut out: String = lines.iter().map(|l| format!("{l}\n")).collect();
    for (label, text) in fields.iter().filter(|(_, t)| !t.trim().is_empty()) {
        out.push_str(&format!("\n## {label}\n{}\n", text.trim()));
    }
    out
}

fn text(row: &Row, name: &str) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(name)?.unwrap_or_default())
}

fn articles(tx: &Transaction) -> Result<()> {
    let mut stmt = tx.prepare("SELECT * FROM article ORDER BY rowid")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let created_at = text(r, "created_at")?;
        let year = r.get::<_, Option<i64>>("year")?.map(|y| y.to_string());
        let who: Vec<String> = [text(r, "authors")?, year.unwrap_or_default()]
            .into_iter()
            .filter(|x| !x.trim().is_empty())
            .collect();
        let mut lines = Vec::new();
        if !who.is_empty() {
            lines.push(who.join(", "));
        }
        let doi = text(r, "doi")?;
        if !doi.is_empty() {
            lines.push(format!("DOI: {doi}"));
        }
        lines.push(match (text(r, "read_state")?.as_str(), text(r, "read_at")?) {
            ("read", day) if !day.is_empty() => format!("Citit la {day}"),
            ("read", _) => "Citit".to_string(),
            _ => "De citit".to_string(),
        });
        if r.get::<_, bool>("starred")? {
            lines.push("Important".to_string());
        }
        match text(r, "verdict")?.as_str() {
            "yes" => lines.push("Merită citit: da".to_string()),
            "partial" => lines.push("Merită citit: parțial".to_string()),
            "no" => lines.push("Merită citit: nu".to_string()),
            _ => {}
        }
        let link = text(r, "code_link")?;
        match r.get::<_, Option<bool>>("code_available")? {
            Some(false) => lines.push("Cod: nu e public".to_string()),
            Some(true) if link.is_empty() => lines.push("Cod: public".to_string()),
            _ if !link.is_empty() => lines.push(format!("Cod: {link}")),
            _ => {}
        }
        let fields = [
            ("Problemă", text(r, "problem")?),
            ("Metodă", text(r, "method")?),
            ("Rezultat", text(r, "result")?),
            ("Ce îmi folosește", text(r, "useful_for_me")?),
            ("Limitări", text(r, "limitations")?),
        ];
        let kept = Kept {
            id: r.get("id")?,
            date: day_of(&created_at),
            archived_at: r.get("archived_at")?,
            source: r.get("source")?,
            updated_at: r.get("updated_at")?,
            created_at,
            report_category: None,
        };
        insert(tx, Some("articol"), &text(r, "title")?, &body(&lines, &fields), &kept)?;
    }
    tx.execute(
        "INSERT OR IGNORE INTO note_link (note_id, target_kind, target_id, auto)
         SELECT article_id, 'idea', idea_id, 0 FROM article_idea ORDER BY rowid",
        [],
    )?;
    Ok(())
}

fn experiments(tx: &Transaction) -> Result<()> {
    let mut stmt = tx.prepare("SELECT * FROM experiment ORDER BY rowid")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let state = match text(r, "state")?.as_str() {
            "running" => "Stare: în lucru",
            "done" => "Stare: încheiat",
            _ => "Stare: planificat",
        };
        let fields = [
            ("Ipoteză", text(r, "hypothesis")?),
            ("Set de date", text(r, "dataset")?),
            ("Metodă", text(r, "method")?),
            ("Metrici", text(r, "metrics")?),
            ("Concluzie", text(r, "conclusion")?),
        ];
        let kept = Kept {
            id: r.get("id")?,
            date: r.get("date")?,
            archived_at: r.get("archived_at")?,
            source: r.get("source")?,
            created_at: r.get("created_at")?,
            updated_at: r.get("updated_at")?,
            report_category: None,
        };
        let body = body(&[state.to_string()], &fields);
        insert(tx, Some("experiment"), &text(r, "title")?, &body, &kept)?;
    }
    tx.execute(
        "INSERT OR IGNORE INTO note_link (note_id, target_kind, target_id, auto)
         SELECT experiment_id, 'idea', idea_id, 0 FROM experiment_idea ORDER BY rowid",
        [],
    )?;
    Ok(())
}

fn journal(tx: &Transaction) -> Result<()> {
    let mut stmt = tx.prepare("SELECT * FROM journal_entry ORDER BY rowid")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let (whole, date) = (text(r, "text")?, text(r, "date")?);
        let label = match text(r, "kind")?.as_str() {
            "decision" => "Decizie",
            "result" => "Rezultat",
            "blocked" => "Blocat",
            _ => "",
        };
        let title = journal_title(&whole, label, &date);
        // The text is repeated below the title only when the title does not hold all of it.
        let text = if title == whole.trim() { "" } else { whole.trim() };
        let body = match (label, text) {
            ("", text) => text.to_string(),
            (label, "") => label.to_string(),
            // A table or a list has to start its own line.
            (label, text) if text.starts_with(['|', '-', '*', '#', '>', '`']) => format!("{label}\n\n{text}"),
            (label, text) => format!("{label}: {text}"),
        };
        let kept = Kept {
            id: r.get("id")?,
            date,
            archived_at: None,
            source: r.get("source")?,
            created_at: r.get("created_at")?,
            updated_at: r.get("updated_at")?,
            report_category: r.get("report_category")?,
        };
        insert(tx, None, &title, &body, &kept)?;
    }
    tx.execute(
        "INSERT OR IGNORE INTO note_link (note_id, target_kind, target_id, auto)
         SELECT id, 'idea', idea_id, 0 FROM journal_entry ORDER BY rowid",
        [],
    )?;
    Ok(())
}

/// The first line, cut at a word when it is long; the kind and the day for an entry that starts with a table.
fn journal_title(whole: &str, label: &str, date: &str) -> String {
    let first = whole.trim().lines().next().unwrap_or_default().trim();
    let line = first.trim_start_matches(['#', '-', '*', '>', ' ']);
    if line.is_empty() || line.starts_with(['|', '`']) {
        let label = if label.is_empty() { "Jurnal" } else { label };
        return format!("{label}, {date}");
    }
    if line.chars().count() <= TITLE_CHARS {
        return line.to_string();
    }
    let cut: String = line.chars().take(TITLE_CHARS).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_journal_title_is_the_first_line_cut_at_a_word() {
        assert_eq!(journal_title("Am citit.\nși altele", "", "2026-03-01"), "Am citit.");
        assert_eq!(
            journal_title("| a | b |", "Rezultat", "2026-03-01"),
            "Rezultat, 2026-03-01"
        );
        assert_eq!(journal_title("- punct", "", "2026-03-01"), "punct");
        let long = "cuvânt ".repeat(30);
        let title = journal_title(&long, "", "2026-03-01");
        assert!(title.ends_with("cuvânt…") && title.chars().count() <= TITLE_CHARS + 1);
    }
}
