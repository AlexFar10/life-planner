-- Migration 0010: a reader's assessment of an article: its limitations, a verdict and whether code is public.
-- Additive: new columns only.
ALTER TABLE article ADD COLUMN limitations TEXT NOT NULL DEFAULT '';
ALTER TABLE article ADD COLUMN verdict TEXT CHECK (verdict IN ('yes', 'no', 'partial'));
ALTER TABLE article ADD COLUMN code_available INTEGER CHECK (code_available IN (0, 1));
ALTER TABLE article ADD COLUMN code_link TEXT;
