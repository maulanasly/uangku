-- What a discount row took off one line. `total` stays the printed line total, so
-- the amount paid for the line is `total - discount`.
ALTER TABLE transaction_items ADD COLUMN discount REAL NOT NULL DEFAULT 0 CHECK (discount >= 0);
