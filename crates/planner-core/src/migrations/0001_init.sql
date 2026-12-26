-- Migration 0001: the whole fixed model. Only ideas, journal and tasks have Engine methods so far.

CREATE TABLE idea (
    id           TEXT PRIMARY KEY,
    parent_id    TEXT REFERENCES idea(id) ON DELETE RESTRICT,
    position     INTEGER NOT NULL DEFAULT 0,
    title        TEXT NOT NULL CHECK (length(trim(title)) > 0),
    description  TEXT NOT NULL DEFAULT '',
    state        TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'paused', 'done')),
    next_step    TEXT NOT NULL DEFAULT '',
    last_move_at TEXT NOT NULL,
    archived_at  TEXT,
    source       TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant')),
    verified     INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);
CREATE INDEX idea_parent ON idea(parent_id, position);

CREATE TABLE journal_entry (
    id         TEXT PRIMARY KEY,
    idea_id    TEXT NOT NULL REFERENCES idea(id) ON DELETE CASCADE,
    date       TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('done', 'decision', 'result', 'blocked')),
    text       TEXT NOT NULL CHECK (length(trim(text)) > 0),
    source     TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant')),
    verified   INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX journal_entry_idea ON journal_entry(idea_id, date);

CREATE TABLE task (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL CHECK (length(trim(title)) > 0),
    kind       TEXT NOT NULL CHECK (kind IN ('research', 'code', 'writing', 'admin')),
    due_date   TEXT,
    done_at    TEXT,
    code_link  TEXT,
    source     TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant')),
    verified   INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX task_due ON task(due_date);

-- Ideas are never deleted (only archived), so the idea side is RESTRICT: no task can lose its idea silently.
CREATE TABLE task_idea (
    task_id TEXT NOT NULL REFERENCES task(id) ON DELETE CASCADE,
    idea_id TEXT NOT NULL REFERENCES idea(id) ON DELETE RESTRICT,
    PRIMARY KEY (task_id, idea_id)
);
CREATE INDEX task_idea_idea ON task_idea(idea_id);

-- A task must keep at least one idea: removing the last link is refused unless the task itself is going away.
CREATE TRIGGER task_idea_keep_last BEFORE DELETE ON task_idea
WHEN EXISTS (SELECT 1 FROM task WHERE id = OLD.task_id)
 AND (SELECT count(*) FROM task_idea WHERE task_id = OLD.task_id) = 1
BEGIN
    SELECT RAISE(ABORT, 'a task needs at least one idea');
END;

CREATE TABLE article (
    id            TEXT PRIMARY KEY,
    title         TEXT NOT NULL CHECK (length(trim(title)) > 0),
    authors       TEXT NOT NULL DEFAULT '',
    year          INTEGER,
    doi           TEXT,
    problem       TEXT NOT NULL DEFAULT '',
    method        TEXT NOT NULL DEFAULT '',
    result        TEXT NOT NULL DEFAULT '',
    useful_for_me TEXT NOT NULL DEFAULT '',
    read_state    TEXT NOT NULL DEFAULT 'to_read' CHECK (read_state IN ('to_read', 'read')),
    read_at       TEXT,
    starred       INTEGER NOT NULL DEFAULT 0 CHECK (starred IN (0, 1)),
    source        TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant')),
    verified      INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE TABLE article_idea (
    article_id TEXT NOT NULL REFERENCES article(id) ON DELETE CASCADE,
    idea_id    TEXT NOT NULL REFERENCES idea(id) ON DELETE CASCADE,
    PRIMARY KEY (article_id, idea_id)
);
CREATE INDEX article_idea_idea ON article_idea(idea_id);

CREATE TABLE note (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL DEFAULT '',
    body       TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- target_id points into the table named by target_kind, so there is no foreign key on it.
CREATE TABLE note_link (
    note_id     TEXT NOT NULL REFERENCES note(id) ON DELETE CASCADE,
    target_kind TEXT NOT NULL CHECK (target_kind IN ('idea', 'task', 'article', 'trip', 'journal_entry')),
    target_id   TEXT NOT NULL,
    PRIMARY KEY (note_id, target_kind, target_id)
);

CREATE TABLE trip (
    id             TEXT PRIMARY KEY,
    title          TEXT NOT NULL CHECK (length(trim(title)) > 0),
    start_date     TEXT,
    end_date       TEXT,
    deadline_date  TEXT,
    deadline_label TEXT NOT NULL DEFAULT '',
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

CREATE TABLE trip_cost (
    id           TEXT PRIMARY KEY,
    trip_id      TEXT NOT NULL REFERENCES trip(id) ON DELETE CASCADE,
    label        TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    currency     TEXT NOT NULL
);
CREATE INDEX trip_cost_trip ON trip_cost(trip_id);

CREATE TABLE trip_prep (
    id      TEXT PRIMARY KEY,
    trip_id TEXT NOT NULL REFERENCES trip(id) ON DELETE CASCADE,
    label   TEXT NOT NULL,
    done    INTEGER NOT NULL DEFAULT 0 CHECK (done IN (0, 1))
);
CREATE INDEX trip_prep_trip ON trip_prep(trip_id);

-- Full-text search over everything searchable; filled by later steps. kind/ref_id say where a hit comes from.
CREATE VIRTUAL TABLE search_index USING fts5(
    kind UNINDEXED,
    ref_id UNINDEXED,
    title,
    body,
    tokenize = 'unicode61 remove_diacritics 2'
);
