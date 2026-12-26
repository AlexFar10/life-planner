-- Migration 0002: archiving for articles and notes, note links to notes (and automatic links),
-- a trip deadline index. Additive: no existing row is lost.

ALTER TABLE article ADD COLUMN archived_at TEXT;
ALTER TABLE note ADD COLUMN archived_at TEXT;

-- SQLite cannot change a CHECK, so note_link is rebuilt with the extra kind 'note' and an `auto` flag
-- (1 = created by resolving [[title]] in the note body, 0 = linked by hand).
CREATE TABLE note_link_new (
    note_id     TEXT NOT NULL REFERENCES note(id) ON DELETE CASCADE,
    target_kind TEXT NOT NULL CHECK (target_kind IN ('idea', 'task', 'article', 'trip', 'journal_entry', 'note')),
    target_id   TEXT NOT NULL,
    auto        INTEGER NOT NULL DEFAULT 0 CHECK (auto IN (0, 1)),
    PRIMARY KEY (note_id, target_kind, target_id)
);
INSERT INTO note_link_new (note_id, target_kind, target_id, auto)
    SELECT note_id, target_kind, target_id, 0 FROM note_link;
DROP TABLE note_link;
ALTER TABLE note_link_new RENAME TO note_link;
CREATE INDEX note_link_target ON note_link(target_kind, target_id);

CREATE INDEX trip_deadline ON trip(deadline_date);
