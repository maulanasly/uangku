-- With sign-ups by invitation only, the link that let someone create an account is
-- held for them, so one link cannot create several accounts.
ALTER TABLE space_invites ADD COLUMN reserved_for TEXT REFERENCES users (id) ON DELETE SET NULL;
