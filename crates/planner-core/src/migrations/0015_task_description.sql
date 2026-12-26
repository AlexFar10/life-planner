-- Migration 0015: a task can say in a few words what it is about, shown when its row is opened.
-- Additive: one new column. The search index is not touched (old tasks have nothing new to find).
ALTER TABLE task ADD COLUMN description TEXT NOT NULL DEFAULT '';
