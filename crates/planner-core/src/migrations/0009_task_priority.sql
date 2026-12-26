-- Migration 0009: a task has a priority (high, medium, low). Existing tasks are medium. Additive.
ALTER TABLE task ADD COLUMN priority TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('high', 'medium', 'low'));
