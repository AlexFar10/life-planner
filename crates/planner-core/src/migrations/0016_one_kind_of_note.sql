-- Migration 0016: articles, experiments and journal entries become notes. A note can carry labels, in the
-- words of the user; copied articles and experiments get one. A theme can have a color.
-- The rows are copied by `convert.rs` right after this script. The old tables stay as they were (no data is
-- dropped); nothing reads them any more.

ALTER TABLE idea ADD COLUMN color TEXT;

-- The list of labels stands on its own: one that no note carries any more stays until the user deletes it.
CREATE TABLE label (
    name TEXT PRIMARY KEY CHECK (length(trim(name)) > 0)
);
CREATE TABLE note_label (
    note_id TEXT NOT NULL REFERENCES note(id) ON DELETE CASCADE,
    label   TEXT NOT NULL REFERENCES label(name) ON UPDATE CASCADE ON DELETE CASCADE,
    PRIMARY KEY (note_id, label)
);
CREATE INDEX note_label_label ON note_label(label);
-- The starting idea gets a name that suits any work, unless the user gave it another one.
UPDATE idea SET title = 'General' WHERE id = '00000000-0000-7000-8000-000000000001' AND title = 'Doctorat general';
-- The day the note is about; empty only between this script and the copy that follows it.
ALTER TABLE note ADD COLUMN date TEXT NOT NULL DEFAULT '';
ALTER TABLE note ADD COLUMN report_category TEXT;
-- An assistant's server of an older version that is still running does not know the column.
CREATE TRIGGER note_needs_a_day AFTER INSERT ON note WHEN NEW.date = ''
BEGIN
    UPDATE note SET date = substr(NEW.created_at, 1, 10) WHERE id = NEW.id;
END;

-- Attachments point at ideas and notes. SQLite cannot change a CHECK, so the table is rebuilt with every row.
DROP TRIGGER attachment_of_idea;
DROP TRIGGER attachment_of_journal_entry;
DROP TRIGGER attachment_of_experiment;
CREATE TABLE attachment_new (
    id          TEXT PRIMARY KEY,
    target_kind TEXT NOT NULL CHECK (target_kind IN ('idea', 'note')),
    target_id   TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('file', 'link')),
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    location    TEXT NOT NULL CHECK (length(trim(location)) > 0),
    source      TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant')),
    verified    INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
INSERT INTO attachment_new
    SELECT id, CASE target_kind WHEN 'idea' THEN 'idea' ELSE 'note' END, target_id, kind, title, location, source,
           verified, created_at, updated_at
    FROM attachment ORDER BY rowid;
DROP TABLE attachment;
ALTER TABLE attachment_new RENAME TO attachment;
CREATE INDEX attachment_target ON attachment(target_kind, target_id);
CREATE TRIGGER attachment_of_idea AFTER DELETE ON idea
BEGIN
    DELETE FROM attachment WHERE target_kind = 'idea' AND target_id = OLD.id;
END;
CREATE TRIGGER attachment_of_note AFTER DELETE ON note
BEGIN
    DELETE FROM attachment WHERE target_kind = 'note' AND target_id = OLD.id;
END;
