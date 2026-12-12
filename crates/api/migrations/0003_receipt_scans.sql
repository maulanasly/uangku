-- Receipt scans kept as training data, only for accounts listed in
-- UANGKU_SCAN_CAPTURE_EMAILS. The image itself lives outside the database under
-- UANGKU_SCAN_CAPTURE_DIR; `image_key` is its path relative to that root.
--
-- `transaction_id` is a soft link: deleting the transaction leaves the scan
-- unlabelled instead of deleting the image's metadata.
CREATE TABLE receipt_scans (
    user_id        TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    id             TEXT NOT NULL,
    created_at     TEXT NOT NULL,
    image_key      TEXT NOT NULL,
    image_mime     TEXT NOT NULL,
    image_sha256   TEXT NOT NULL,
    -- Engine that produced the draft: local, llm, or fixture.
    provider       TEXT NOT NULL,
    -- Local engine response: text, lines with boxes and scores, image size.
    ocr_json       TEXT,
    -- The draft shown to the user (ReceiptData as JSON).
    parsed_json    TEXT NOT NULL,
    transaction_id TEXT,
    -- 1 when the user confirmed the saved values match the receipt.
    verified       INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    linked_at      TEXT,
    PRIMARY KEY (user_id, id)
);

CREATE INDEX idx_receipt_scans_user_created ON receipt_scans (user_id, created_at);
