-- Migration 0012: an optional report category on tasks, journal entries and trips, for the activity report.
-- Additive: new nullable columns only.
ALTER TABLE task ADD COLUMN report_category TEXT;
ALTER TABLE journal_entry ADD COLUMN report_category TEXT;
ALTER TABLE trip ADD COLUMN report_category TEXT;
