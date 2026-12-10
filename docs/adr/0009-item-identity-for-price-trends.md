# ADR-0009: Item Identity for Price Trends (Web Only)

- **Status:** Accepted (Phase 1); Phase 2 planned
- **Date:** 2026-12-10

## Context

Price history (WEB-044) grouped purchases by the printed name, ignoring case and spaces.
The owner's own receipts show why that cannot track a price over time:

- tills truncate and abbreviate per chain: `POP MIE PD.DWR AYM75`, `TONG TJI JASM T/A.25`;
- brands are misspelled by the till: `KNZLER SNGLES KJU 65`, `KANZLR BAKSO ORI 48G`;
- sizes are glued on or have no unit: `NESTLE PURE LIFE 600`, `ULTRA KCNG HIJAU 250`;
- multipacks: `OREO CHO & VAN 2X137`, `LUWAK WHT ORGL 20X20`;
- promotion lines: `P CRDN UWL, DISC50%`;
- shop names vary: `BARAT-JAKARTA UTARA Indimaret`.

The owner decided: the abbreviation and brand dictionary is shared by every account;
per-account product matches (Phase 2) stay private; a local model may later suggest
product names with the owner confirming; all of this is web-only for now.

## Decision

Phase 1, rules only, no schema change:

- `crates/api/src/item_names.rs` turns a printed name into an identity: brand (exact
  spellings, or one edit away for brands of six letters or more), words with
  unambiguous abbreviations expanded (`AYM` ayam, `KJU` keju, `M/GORENG` minyak goreng,
  ...), size in ml or g with pack count (litres and kilograms converted; a bare number
  takes the brand's usual unit), and a promotion flag. Unknown words are kept as
  printed, so a guess never merges two products.
- Purchases group by that identity's key; the readable name is built from it
  (`Kanzler Singles Keju 65 g`); the printed names are listed on the item page.
- Prices are also shown per 100 ml or 100 g when the size is known.
- Promotion lines stay in the history but out of latest, average, minimum, and maximum.
- Shops compare by chain (`receipt_enrich::shop_name`, also one edit away for names of
  six letters or more), computed when read; saved transactions are not rewritten.

Phase 2 (planned): `products` and `product_aliases` tables, matching on save (alias, then
the till's item code, then the Phase 1 key, then a close match offered only as a
suggestion), and "Same product?" confirmations that create per-account aliases.
Phase 3: monthly median price per product and chain, and a personal basket index.
Phase 4: local-model name suggestions, confirmed by the owner.

## Consequences

- Product names on the web read differently from the Flutter app, which still groups by
  the printed name. The port is WEB-056 in `docs/web-backlog.md`.
- New brands and abbreviations go in the tables in `item_names.rs` with a test. Add an
  abbreviation only when it means one word on every receipt.
- A key change regroups history automatically, since nothing is stored. Phase 2 will
  store the product on each line, after which key changes need a migration.
