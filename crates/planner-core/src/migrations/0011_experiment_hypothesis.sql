-- Migration 0011: an experiment states the hypothesis it tests. Additive.
ALTER TABLE experiment ADD COLUMN hypothesis TEXT NOT NULL DEFAULT '';
