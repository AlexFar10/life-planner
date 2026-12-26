-- Migration 0003: notes, trips, trip costs and trip preparation items carry `source` and `verified`
-- like the other kinds. Additive: every existing row becomes the user's own and already verified.

ALTER TABLE note ADD COLUMN source TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant'));
ALTER TABLE note ADD COLUMN verified INTEGER NOT NULL DEFAULT 1 CHECK (verified IN (0, 1));

ALTER TABLE trip ADD COLUMN source TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant'));
ALTER TABLE trip ADD COLUMN verified INTEGER NOT NULL DEFAULT 1 CHECK (verified IN (0, 1));

ALTER TABLE trip_cost ADD COLUMN source TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant'));
ALTER TABLE trip_cost ADD COLUMN verified INTEGER NOT NULL DEFAULT 1 CHECK (verified IN (0, 1));

ALTER TABLE trip_prep ADD COLUMN source TEXT NOT NULL DEFAULT 'user' CHECK (source IN ('user', 'assistant'));
ALTER TABLE trip_prep ADD COLUMN verified INTEGER NOT NULL DEFAULT 1 CHECK (verified IN (0, 1));
