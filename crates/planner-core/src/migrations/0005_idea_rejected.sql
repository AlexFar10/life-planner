-- Migration 0005: an idea can be "rejected" (tried and dropped). Only the allowed values of idea.state change.
PRAGMA writable_schema = ON;
UPDATE sqlite_master
   SET sql = replace(sql, '''paused'', ''done'')', '''paused'', ''done'', ''rejected'')')
 WHERE type = 'table' AND name = 'idea';
