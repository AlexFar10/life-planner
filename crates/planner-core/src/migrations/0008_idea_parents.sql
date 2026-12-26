-- Migration 0008: an idea can sit under more than one parent. `idea.parent_id` stays the idea's first
-- (primary) parent; this table holds the extra ones. Additive: no row changes.

CREATE TABLE idea_extra_parent (
    idea_id   TEXT NOT NULL REFERENCES idea(id) ON DELETE CASCADE,
    parent_id TEXT NOT NULL REFERENCES idea(id) ON DELETE CASCADE,
    PRIMARY KEY (idea_id, parent_id),
    CHECK (idea_id <> parent_id)
);
CREATE INDEX idea_extra_parent_parent ON idea_extra_parent(parent_id);
