-- One account's answers about which receipt names are the same product (ADR-0009
-- phase 2). Names are readable product names; the grouping key is derived from them
-- when read, so dictionary changes do not strand an answer.
CREATE TABLE product_aliases (
    user_id      TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The name folded into another product.
    alias_name   TEXT NOT NULL,
    -- The product it belongs to; never itself an alias.
    product_name TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    PRIMARY KEY (user_id, alias_name)
);

-- Pairs confirmed to be different, so they are not suggested again.
CREATE TABLE product_separations (
    user_id    TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name_a     TEXT NOT NULL,
    name_b     TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (user_id, name_a, name_b)
);
