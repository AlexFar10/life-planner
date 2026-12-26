-- Migration 0007: experiments (dataset, method, metrics, conclusion), linked to ideas like articles are.
-- Additive. No verification flag: what the assistant adds is recorded in `source` only.

CREATE TABLE experiment (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL CHECK (length(trim(title)) > 0),
    date        TEXT NOT NULL,
    state       TEXT NOT NULL DEFAULT 'planned' CHECK (state IN ('planned', 'running', 'done')),
    dataset     TEXT NOT NULL DEFAULT '',
    method      TEXT NOT NULL DEFAULT '',
    metrics     TEXT NOT NULL DEFAULT '',
    conclusion  TEXT NOT NULL DEFAULT '',
    archived_at TEXT,
    source      TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant')),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX experiment_date ON experiment(date);

CREATE TABLE experiment_idea (
    experiment_id TEXT NOT NULL REFERENCES experiment(id) ON DELETE CASCADE,
    idea_id       TEXT NOT NULL REFERENCES idea(id) ON DELETE CASCADE,
    PRIMARY KEY (experiment_id, idea_id)
);
CREATE INDEX experiment_idea_idea ON experiment_idea(idea_id);

CREATE TRIGGER attachment_of_experiment AFTER DELETE ON experiment
BEGIN
    DELETE FROM attachment WHERE target_kind = 'experiment' AND target_id = OLD.id;
END;
