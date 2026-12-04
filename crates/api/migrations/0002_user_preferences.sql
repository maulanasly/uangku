-- Display preferences live on the account so they follow the user across browsers.
ALTER TABLE users ADD COLUMN currency TEXT NOT NULL DEFAULT '$';
ALTER TABLE users ADD COLUMN theme TEXT NOT NULL DEFAULT 'system'
    CHECK (theme IN ('system', 'light', 'dark'));
