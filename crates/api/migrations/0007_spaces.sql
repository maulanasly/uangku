-- Records belong to a space instead of a user (ADR-0010). Everyone has a personal
-- space with the same id as their account, so existing rows keep their owner id; a
-- group is a space several accounts are members of.
CREATE TABLE spaces (
    id          TEXT PRIMARY KEY NOT NULL,
    -- Set on a personal space, which goes with its account. NULL for a group.
    personal_of TEXT UNIQUE REFERENCES users (id) ON DELETE CASCADE,
    -- A personal space takes its name and currency from the app and the account.
    name        TEXT NOT NULL DEFAULT '',
    currency    TEXT,
    created_at  TEXT NOT NULL
);

-- Groups only; a personal space needs no membership row.
CREATE TABLE space_members (
    space_id  TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    user_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role      TEXT NOT NULL CHECK (role IN ('owner', 'member')),
    joined_at TEXT NOT NULL,
    PRIMARY KEY (space_id, user_id)
);
CREATE INDEX idx_space_members_user ON space_members (user_id);
CREATE UNIQUE INDEX idx_space_members_one_owner ON space_members (space_id) WHERE role = 'owner';

-- One-use links. Only a hash of the token is kept, as for sessions.
CREATE TABLE space_invites (
    id         TEXT PRIMARY KEY NOT NULL,
    space_id   TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    used_at    TEXT
);
CREATE INDEX idx_space_invites_space ON space_invites (space_id);

ALTER TABLE users ADD COLUMN display_name TEXT NOT NULL DEFAULT '';

INSERT INTO spaces (id, personal_of, created_at) SELECT id, id, created_at FROM users;

-- SQLite cannot change a foreign key in place: move each table aside, recreate it
-- keyed by space, copy, then drop the old ones, children first so nothing cascades.
ALTER TABLE categories RENAME TO old_categories;
ALTER TABLE transactions RENAME TO old_transactions;
ALTER TABLE transaction_items RENAME TO old_transaction_items;
ALTER TABLE budgets RENAME TO old_budgets;
ALTER TABLE shopping_lists RENAME TO old_shopping_lists;
ALTER TABLE shopping_list_items RENAME TO old_shopping_list_items;
ALTER TABLE product_aliases RENAME TO old_product_aliases;
ALTER TABLE product_separations RENAME TO old_product_separations;

CREATE TABLE categories (
    space_id TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    id       TEXT NOT NULL,
    name     TEXT NOT NULL,
    icon     TEXT NOT NULL,
    kind     TEXT NOT NULL DEFAULT 'expense' CHECK (kind IN ('expense', 'income')),
    PRIMARY KEY (space_id, id)
);
INSERT INTO categories (space_id, id, name, icon, kind)
SELECT user_id, id, name, icon, kind FROM old_categories;

CREATE TABLE transactions (
    space_id           TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    id                 TEXT NOT NULL,
    date               TEXT NOT NULL,
    amount             REAL NOT NULL,
    category           TEXT NOT NULL,
    merchant           TEXT NOT NULL,
    note               TEXT NOT NULL,
    receipt_image_path TEXT,
    type               TEXT NOT NULL DEFAULT 'expense' CHECK (type IN ('expense', 'income')),
    -- Who added it; kept apart from the space so a group outlives its members' accounts.
    created_by         TEXT REFERENCES users (id) ON DELETE SET NULL,
    PRIMARY KEY (space_id, id),
    FOREIGN KEY (space_id, category) REFERENCES categories (space_id, id)
);
INSERT INTO transactions
    (space_id, id, date, amount, category, merchant, note, receipt_image_path, type, created_by)
SELECT user_id, id, date, amount, category, merchant, note, receipt_image_path, type, user_id
FROM old_transactions;

CREATE TABLE transaction_items (
    space_id       TEXT NOT NULL,
    id             TEXT NOT NULL,
    transaction_id TEXT NOT NULL,
    name           TEXT NOT NULL,
    quantity       REAL NOT NULL DEFAULT 1,
    unit_price     REAL,
    weight         REAL,
    total          REAL NOT NULL,
    position       INTEGER NOT NULL DEFAULT 0,
    -- `total` is the printed line total; the line cost `total - discount`.
    discount       REAL NOT NULL DEFAULT 0 CHECK (discount >= 0),
    PRIMARY KEY (space_id, id),
    FOREIGN KEY (space_id, transaction_id) REFERENCES transactions (space_id, id)
        ON DELETE CASCADE
);
INSERT INTO transaction_items
    (space_id, id, transaction_id, name, quantity, unit_price, weight, total, position, discount)
SELECT user_id, id, transaction_id, name, quantity, unit_price, weight, total, position, discount
FROM old_transaction_items;

CREATE TABLE budgets (
    space_id        TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    id              TEXT NOT NULL,
    category_id     TEXT NOT NULL,
    effective_month TEXT NOT NULL,
    monthly_limit   REAL,
    PRIMARY KEY (space_id, id),
    UNIQUE (space_id, category_id, effective_month),
    FOREIGN KEY (space_id, category_id) REFERENCES categories (space_id, id)
        ON DELETE CASCADE
);
INSERT INTO budgets (space_id, id, category_id, effective_month, monthly_limit)
SELECT user_id, id, category_id, effective_month, monthly_limit FROM old_budgets;

CREATE TABLE shopping_lists (
    space_id  TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    id        TEXT NOT NULL,
    name      TEXT NOT NULL,
    date      TEXT NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (space_id, id)
);
INSERT INTO shopping_lists (space_id, id, name, date, completed)
SELECT user_id, id, name, date, completed FROM old_shopping_lists;

CREATE TABLE shopping_list_items (
    space_id   TEXT NOT NULL,
    id         TEXT NOT NULL,
    list_id    TEXT NOT NULL,
    name       TEXT NOT NULL,
    quantity   REAL NOT NULL DEFAULT 1,
    unit_price REAL,
    total      REAL NOT NULL DEFAULT 0,
    checked    INTEGER NOT NULL DEFAULT 0,
    position   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (space_id, id),
    FOREIGN KEY (space_id, list_id) REFERENCES shopping_lists (space_id, id) ON DELETE CASCADE
);
INSERT INTO shopping_list_items
    (space_id, id, list_id, name, quantity, unit_price, total, checked, position)
SELECT user_id, id, list_id, name, quantity, unit_price, total, checked, position
FROM old_shopping_list_items;

CREATE TABLE product_aliases (
    space_id     TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    alias_name   TEXT NOT NULL,
    product_name TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    PRIMARY KEY (space_id, alias_name)
);
INSERT INTO product_aliases (space_id, alias_name, product_name, created_at)
SELECT user_id, alias_name, product_name, created_at FROM old_product_aliases;

CREATE TABLE product_separations (
    space_id   TEXT NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    name_a     TEXT NOT NULL,
    name_b     TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (space_id, name_a, name_b)
);
INSERT INTO product_separations (space_id, name_a, name_b, created_at)
SELECT user_id, name_a, name_b, created_at FROM old_product_separations;

DROP TABLE old_transaction_items;
DROP TABLE old_transactions;
DROP TABLE old_budgets;
DROP TABLE old_categories;
DROP TABLE old_shopping_list_items;
DROP TABLE old_shopping_lists;
DROP TABLE old_product_aliases;
DROP TABLE old_product_separations;

CREATE INDEX idx_transactions_space_date ON transactions (space_id, date);
CREATE INDEX idx_transactions_space_category ON transactions (space_id, category);
CREATE INDEX idx_transaction_items_transaction ON transaction_items (space_id, transaction_id);
CREATE INDEX idx_budgets_lookup ON budgets (space_id, category_id, effective_month);
CREATE INDEX idx_shopping_list_items_list ON shopping_list_items (space_id, list_id);

-- A scan stays with whoever took it; this says which space its transaction went to.
ALTER TABLE receipt_scans ADD COLUMN space_id TEXT;
UPDATE receipt_scans SET space_id = user_id WHERE transaction_id IS NOT NULL;
