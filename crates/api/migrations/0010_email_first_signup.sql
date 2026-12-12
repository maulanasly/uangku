-- With email set up, an account is made only once its address is proven, so accounts
-- waiting for that no longer exist.
ALTER TABLE users DROP COLUMN email_verified_at;

CREATE TABLE signups (
    token_hash  TEXT PRIMARY KEY NOT NULL,
    email       TEXT NOT NULL COLLATE NOCASE,
    -- Hash of the group invite the person came with, when sign-ups need one.
    invite_hash TEXT,
    expires_at  TEXT NOT NULL
);

-- Links now reset a password or change an address; both can simply be asked for again.
DROP TABLE email_tokens;
CREATE TABLE email_tokens (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    purpose    TEXT NOT NULL CHECK (purpose IN ('reset', 'change')),
    -- Where the link was sent: the account's address, or the one it is changing to.
    email      TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

CREATE INDEX idx_email_tokens_user ON email_tokens (user_id);
