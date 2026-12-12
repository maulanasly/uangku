# ADR-0008: Web-Only Receipt Clean-Up, Dart Port Deferred

- **Status:** Accepted
- **Date:** 2026-12-09

## Context

`crates/api/src/receipt_parser.rs` is a port of the Flutter parser
(`lib/core/utils/receipt_parser.dart`). `AGENTS.md` asks for both to change together and
share the fixtures in `test/fixtures` and `crates/api/tests/fixtures/receipts/text`.

Scans captured for training (ADR-0007) showed two failures the parser does not handle:

1. **Chains printed as a logo.** Indomaret and Alfamart print their name as an image, so
   the merchant was empty or a promo line (`VC NUTRIJEL KONNYAKU/FORISA NU :`). Lawson and
   IKEA slips show the operating company instead (`PT. LANCAR WIGUNA SEJAHTERA`,
   `PT. RUMAH MEBEL NUSANTARA`).
2. **Header and terminal lines read as items.** A BCA card slip produced
   `TERM# DX 771710` as an item; a Dutch receipt produced its street number and table
   number as items.

The owner decided to fix these on the web first and port them to the Flutter app later.

## Decision

Add the fixes as a separate web-only step, `crates/api/src/receipt_enrich.rs`, run after
`parse_lines` (and after the vision model's JSON) in `crates/api/src/ocr.rs`. The ported
parser keeps its behaviour, so its shared fixture tests still describe both apps.

- **Chain names:** a short table of chains and clues that only they print (company name,
  hotline, brand in a payment line). When a clue matches and the merchant does not already
  name the chain, the merchant becomes the chain: Indomaret, Alfamidi, Alfamart, Lawson,
  Superindo, Hypermart, IKEA.
- **Non-items:** items whose name starts with an identifier word (`TERM`, `APPR`, `NPWP`,
  `TAFEL`, …, whole word only so `TEH` and `TELUR` stay) and items costing more than the
  receipt before discounts are dropped; the reconciliation warning is recomputed.
- `receipt_parser::reconciliation_warning` was extracted from `parse_lines` without
  changing its behaviour so the clean-up can reuse it.

Measured on the owner's 9 captured scans: both Indomaret slips now read "Indomaret", the
IKEA slip "IKEA", and all 9 reconcile with no warning. On the public fixture photos, the
BCA slip no longer invents an item and the Dutch receipt keeps only the dish.

## Consequences

- The Flutter app and the web app now disagree on these receipts: Flutter still shows an
  empty or promo-line merchant and the junk items. This is tracked as WEB-055 in
  `docs/web-backlog.md`.
- Picking it up: port `receipt_enrich.rs` (one table and two functions) to Dart as a step
  after `ReceiptParser.parse`, add the same unit cases to the Flutter tests, then remove
  the exception from `AGENTS.md` and mark WEB-055 done. The parser itself needs no change.
- New chains go in the `CHAINS` table with a test. Prefer clues that are printed as text
  (company names, hotlines) over brand names that only appear in logos.

## Addendum (2026-12-12)

`receipt_enrich.rs` also takes a quantity printed above its item (`2.0 X 5500`) when it
multiplies out to the item's total. Like the rest, its Dart port is deferred (WEB-055).

Also web-only: a chain named with one letter misread (`Indimaret`) names the merchant.
The row rebuilding in `ocr.rs` (local slope on curled paper, scraps from the background
dropped) feeds both parsers' rules but has no Dart counterpart: the Flutter app reads
text, not boxes.
