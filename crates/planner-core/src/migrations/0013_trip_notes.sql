-- Migration 0013: free Markdown notes on a trip (documents and entry, transport, lodging, money, emergencies).
-- Additive: one new column.
ALTER TABLE trip ADD COLUMN notes TEXT NOT NULL DEFAULT '';
