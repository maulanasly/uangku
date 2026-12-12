-- Counts edits, so saving a form opened before someone else's edit can be noticed.
ALTER TABLE transactions ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
