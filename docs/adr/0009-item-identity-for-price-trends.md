# ADR-0009: Item Identity for Price Trends (Web Only)

- **Status:** Accepted (Phases 1 to 3)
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

Phase 2, per-account answers (`crates/api/src/routes/products.rs`, migration 0005):

- `product_aliases` records "same product" and `product_separations` records "not the
  same". Both hold readable names and apply when prices are read, so an answer covers
  past purchases at once, is undoable, and never rewrites a saved transaction. The
  original plan linked every saved line to a `products` row; that stored more, needed a
  backfill, and made undo harder, so it was dropped.
- Likely pairs are suggested, never applied: every word of the shorter name must match
  (exactly, as an abbreviation, or one edit away), at most one word is left over, and
  sizes must not conflict. Any two products can also be joined by hand on the item page.
- Different known sizes cannot be joined: their prices are not one trend.
- Not done: matching by the till's item code, which the parser reads but nothing saves.

Phase 3, trends (`crates/api/src/routes/price_trends.rs`):

- The last 3 (or 6) months are compared with the same length before, using the median
  regular price in each. The plan said monthly medians; with a few purchases a month
  those are mostly single prices, so whole windows are steadier.
- A product is compared only with itself at the same shop. Purchases with no shop are
  left out. Buying elsewhere must not read as inflation.
- The basket figure prices what was bought recently at the earlier prices, so it weighs
  products by spending. It needs three products and states how much it covers.
- A change beyond threefold is listed as a likely misread receipt, outside the basket.
- The item chart draws one line per shop, through regular prices only.

Phase 4: local-model name suggestions, confirmed by the owner.

## Consequences

- Product names on the web read differently from the Flutter app, which still groups by
  the printed name. The port is WEB-056 in `docs/web-backlog.md`.
- New brands and abbreviations go in the tables in `item_names.rs` with a test. Add an
  abbreviation only when it means one word on every receipt.
- A key change regroups history automatically, since keys are never stored. Answers hold
  readable names and derive their keys when read, so they normally survive it too.
