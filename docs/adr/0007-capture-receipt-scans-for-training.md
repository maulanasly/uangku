# ADR-0007: Capture Receipt Scans as Training Data

- **Status:** Accepted
- **Date:** 2026-12-08

## Context

Receipt accuracy is limited by the parser's heuristics and the local OCR engine
(ADR-0006). Improving either with trained models needs labelled examples: the image, what
the OCR read, and the correct result. There is no such dataset. The scanner flow already
produces the correct result for free: the user fixes the draft and saves a transaction.
Before this change the image, the OCR output, and the draft were discarded after parsing.

Training happens on a development machine with a GPU. The VPS (2 vCPU, 2 GB, no GPU) only
runs models once they beat the current pipeline.

## Decision

Keep scans for an explicit allow-list of accounts and use the saved transaction as the
label.

- Off unless `UANGKU_SCAN_CAPTURE_DIR` and `UANGKU_SCAN_CAPTURE_EMAILS` are both set. For
  now the list holds only the owner's account.
- Images are files under the capture directory, not database rows and not in `--backup`.
  Rows store a relative key, so moving images to object storage later changes the store,
  not the schema.
- `receipt_scans` stores the local engine's lines with boxes and scores (also when auto
  mode fell back to the LLM), the draft, and the provider.
- The parse response returns `scanId`; saving the transaction sends it back with
  `scanVerified`, set by an unticked-by-default "These values match the receipt" checkbox.
  Only verified scans are training labels; others are kept for pre-labelling.
- The label is read at export time from the current transaction, so later corrections
  count. Deleting the transaction leaves the scan unlabelled.
- `uangku-api --export-scans <dir>` writes `labels.jsonl` and `images/` for the training
  machine (`make export-scans` locally, rsync from the VPS).
- Capture is best effort: storage errors are logged and never fail the parse, and a stale
  or foreign `scanId` never blocks saving.

## Consequences

Positive:

- Labels come from normal use, with no separate labelling tool.
- Box geometry enables line-role classification and row grouping experiments.
- Failure cases (local OCR found nothing) are kept, which are the most useful examples.

Negative:

- Personal receipts accumulate on the VPS disk outside backups; losing the directory loses
  the images but not the labels.
- Opening capture to other accounts needs consent copy in the UI and a deletion path; both
  are out of scope while only the owner is listed.
- A scan whose transaction is saved without ticking the checkbox is unlabelled data until
  a review screen exists.
