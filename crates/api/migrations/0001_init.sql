CREATE TABLE categories (
    id   TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    icon TEXT NOT NULL
);

CREATE TABLE transactions (
    id                 TEXT PRIMARY KEY NOT NULL,
    date               TEXT NOT NULL,
    amount             REAL NOT NULL,
    category           TEXT NOT NULL REFERENCES categories (id),
    merchant           TEXT NOT NULL,
    note               TEXT NOT NULL,
    receipt_image_path TEXT,
    type               TEXT NOT NULL DEFAULT 'expense' CHECK (type IN ('expense', 'income'))
);

CREATE INDEX idx_transactions_date ON transactions (date);
CREATE INDEX idx_transactions_category ON transactions (category);

CREATE TABLE transaction_items (
    id             TEXT PRIMARY KEY NOT NULL,
    transaction_id TEXT NOT NULL REFERENCES transactions (id) ON DELETE CASCADE,
    name           TEXT NOT NULL,
    quantity       REAL NOT NULL DEFAULT 1,
    unit_price     REAL,
    weight         REAL,
    total          REAL NOT NULL,
    position       INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_transaction_items_transaction ON transaction_items (transaction_id);

CREATE TABLE budgets (
    id            TEXT PRIMARY KEY NOT NULL,
    category_id   TEXT NOT NULL UNIQUE REFERENCES categories (id),
    monthly_limit REAL NOT NULL
);

CREATE TABLE shopping_lists (
    id        TEXT PRIMARY KEY NOT NULL,
    name      TEXT NOT NULL,
    date      TEXT NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE shopping_list_items (
    id         TEXT PRIMARY KEY NOT NULL,
    list_id    TEXT NOT NULL REFERENCES shopping_lists (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    quantity   REAL NOT NULL DEFAULT 1,
    unit_price REAL,
    total      REAL NOT NULL DEFAULT 0,
    checked    INTEGER NOT NULL DEFAULT 0,
    position   INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_shopping_list_items_list ON shopping_list_items (list_id);

INSERT INTO categories (id, name, icon) VALUES
    ('cat_food', 'Food & Dining', 'restaurant'),
    ('cat_transport', 'Transportation', 'directions_car'),
    ('cat_salary', 'Salary', 'payments');
