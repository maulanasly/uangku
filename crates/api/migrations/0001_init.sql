-- Every row belongs to exactly one user. Composite primary keys `(user_id, id)`
-- keep the Flutter-compatible ids (e.g. `cat_food`) valid per account instead of
-- globally, so each new account can be seeded with the same defaults.
--
-- This migration was rewritten before the web app was deployed anywhere; delete
-- any local `data/uangku.sqlite` created before user scoping.

CREATE TABLE users (
    id            TEXT PRIMARY KEY NOT NULL,
    email         TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    created_at    TEXT NOT NULL
);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

CREATE INDEX idx_sessions_user ON sessions (user_id);

CREATE TABLE categories (
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    id      TEXT NOT NULL,
    name    TEXT NOT NULL,
    icon    TEXT NOT NULL,
    PRIMARY KEY (user_id, id)
);

CREATE TABLE transactions (
    user_id            TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    id                 TEXT NOT NULL,
    date               TEXT NOT NULL,
    amount             REAL NOT NULL,
    category           TEXT NOT NULL,
    merchant           TEXT NOT NULL,
    note               TEXT NOT NULL,
    receipt_image_path TEXT,
    type               TEXT NOT NULL DEFAULT 'expense' CHECK (type IN ('expense', 'income')),
    PRIMARY KEY (user_id, id),
    FOREIGN KEY (user_id, category) REFERENCES categories (user_id, id)
);

CREATE INDEX idx_transactions_user_date ON transactions (user_id, date);
CREATE INDEX idx_transactions_user_category ON transactions (user_id, category);

CREATE TABLE transaction_items (
    user_id        TEXT NOT NULL,
    id             TEXT NOT NULL,
    transaction_id TEXT NOT NULL,
    name           TEXT NOT NULL,
    quantity       REAL NOT NULL DEFAULT 1,
    unit_price     REAL,
    weight         REAL,
    total          REAL NOT NULL,
    position       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, id),
    FOREIGN KEY (user_id, transaction_id) REFERENCES transactions (user_id, id)
        ON DELETE CASCADE
);

CREATE INDEX idx_transaction_items_transaction ON transaction_items (user_id, transaction_id);

-- Budgets are versioned by `effective_month` ('YYYY-MM'). The limit for a month is
-- the newest row at or before it, so editing a limit changes this month onward and
-- leaves past months comparable. `monthly_limit IS NULL` is a tombstone: the budget
-- stops applying from that month on, while earlier months keep their history.
CREATE TABLE budgets (
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    id              TEXT NOT NULL,
    category_id     TEXT NOT NULL,
    effective_month TEXT NOT NULL,
    monthly_limit   REAL,
    PRIMARY KEY (user_id, id),
    UNIQUE (user_id, category_id, effective_month),
    -- Budgets are configuration: deleting the category removes its history.
    FOREIGN KEY (user_id, category_id) REFERENCES categories (user_id, id)
        ON DELETE CASCADE
);

CREATE INDEX idx_budgets_lookup ON budgets (user_id, category_id, effective_month);

CREATE TABLE shopping_lists (
    user_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    id        TEXT NOT NULL,
    name      TEXT NOT NULL,
    date      TEXT NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, id)
);

CREATE TABLE shopping_list_items (
    user_id    TEXT NOT NULL,
    id         TEXT NOT NULL,
    list_id    TEXT NOT NULL,
    name       TEXT NOT NULL,
    quantity   REAL NOT NULL DEFAULT 1,
    unit_price REAL,
    total      REAL NOT NULL DEFAULT 0,
    checked    INTEGER NOT NULL DEFAULT 0,
    position   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, id),
    FOREIGN KEY (user_id, list_id) REFERENCES shopping_lists (user_id, id) ON DELETE CASCADE
);

CREATE INDEX idx_shopping_list_items_list ON shopping_list_items (user_id, list_id);
