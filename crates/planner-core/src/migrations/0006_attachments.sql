-- Migration 0006: files and links attached to ideas, journal entries and (from 0007) experiments.
-- A file is only a path on the user's disk; the program never copies, moves or deletes it.
-- Additive: no existing table changes.

CREATE TABLE attachment (
    id          TEXT PRIMARY KEY,
    target_kind TEXT NOT NULL CHECK (target_kind IN ('idea', 'journal_entry', 'experiment')),
    target_id   TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('file', 'link')),
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    location    TEXT NOT NULL CHECK (length(trim(location)) > 0),
    source      TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant')),
    verified    INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX attachment_target ON attachment(target_kind, target_id);

-- The target is polymorphic, so no foreign key: these triggers keep it from outliving its owner.
CREATE TRIGGER attachment_of_idea AFTER DELETE ON idea
BEGIN
    DELETE FROM attachment WHERE target_kind = 'idea' AND target_id = OLD.id;
END;
CREATE TRIGGER attachment_of_journal_entry AFTER DELETE ON journal_entry
BEGIN
    DELETE FROM attachment WHERE target_kind = 'journal_entry' AND target_id = OLD.id;
END;
