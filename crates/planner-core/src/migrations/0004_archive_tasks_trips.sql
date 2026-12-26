-- Migration 0004: tasks and trips can be archived like ideas, articles and notes (hidden, not deleted).
-- Additive: every existing row stays visible.

ALTER TABLE task ADD COLUMN archived_at TEXT;
ALTER TABLE trip ADD COLUMN archived_at TEXT;
