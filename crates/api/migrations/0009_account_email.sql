-- Accounts made before emails were confirmed keep working as they are.
ALTER TABLE users ADD COLUMN email_verified_at TEXT;
UPDATE users SET email_verified_at = created_at;

-- Links sent by email. Only a hash is stored, and `email` is the address the link went
-- to: it stops working when the account moves to another one.
CREATE TABLE email_tokens (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    purpose    TEXT NOT NULL CHECK (purpose IN ('verify', 'reset')),
    email      TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

CREATE INDEX idx_email_tokens_user ON email_tokens (user_id);
