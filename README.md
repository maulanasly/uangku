# uangku

> **An older, open-source version.** This repository is a snapshot of an app that is now
> developed privately as a separate product. It is published under the
> [AGPL-3.0](LICENSE) and updated occasionally, in one direction only. Pull requests are not
> accepted; see [CONTRIBUTING.md](CONTRIBUTING.md).

A personal money tracker built with Flutter. Track expenses against per-category monthly budgets, scan receipts with on-device OCR, categorize transactions, and view analytics — all offline-first.

## Features

- **Dashboard** — monthly spending with a budget progress bar, a daily pacing card (day-of-month progress + per-day allowance) for the current month, per-category budget bars (turns red when over limit), and month navigation
- **Budgets** — set a monthly spending limit per category in Settings; see how much is spent vs. budgeted
- **Transactions** — search, filter, and sort your transaction history, with a quick-add button matching the dashboard
- **Add Transaction** — item-based manual expense entry (category first, then one or more line items with optional weight, quantity, unit price, and total) or receipt scanning
- **Receipt Scanner** — on-device OCR that extracts individual line items (name, quantity, price) alongside merchant, total, and date. Scanned data is editable in a review dialog before saving.
- **Shopping Lists** — plan a trip as a checklist (a dedicated "Lists" tab): add items manually or scan a list/receipt to import item names, edit quantity and unit price inline, tick items off while shopping, then convert all checked items into a single expense via the review dialog. Checked items leave the list, and a list is marked completed once emptied.
- **Analytics** — filter spending by date range (All time, Last 30 days, Last 90 days, Last 6 months, This year, or a custom picker; defaults to Last 30 days). Short ranges render a day-by-day spending trend; longer ranges aggregate by month. Includes a category donut chart (tap a slice to highlight it), a current-month "budget vs. spent" comparison (the budget line is drawn on the trend chart only when the range is the current lone month), top items per category, a full category breakdown, and a category trend comparing the selected period against the preceding period of equal length
- **Settings** — manage categories with visual icon picker, set per-category budgets, export/import CSV (line items included, so backups round-trip completely), choose a currency symbol via visual selector, reset all transaction data

The UI uses an Airy Blue Material 3 theme (sky blue `#4F8CFF` / fresh green / amber accent on a cool mist surface). See `lib/core/theme/app_theme.dart`. Receipt line items are stored in a dedicated `transaction_items` table (schema v5; a `budgets` table holds per-category monthly limits; items may carry an optional `weight`; `shopping_lists` and `shopping_list_items` store checklist state, with items cascading when a list is deleted). Deleting a transaction cascades to its items, but the dashboard's undo restores both the transaction and its line items. Money values are displayed with compact notation — `1.2K`/`1.23M` (English suffixes) for amounts of 1,000 and up (`lib/core/utils/money_format.dart`); editable inputs always use plain numbers.

## Getting Started

### Prerequisites

- Flutter SDK >=3.2.0 <4.0.0 (developed on 3.44.2)
- Dart

### Setup

1. Clone the repo.
2. Create a `.env` file in the project root (the app loads it on startup and will crash without it):

   ```env
   GEMINI_API_KEY=<your key>
   ```

   `GEMINI_API_KEY` is only required for the cloud receipt-parsing fallback (when on-device OCR fails or on web). There is no `.env.example`; create `.env` manually.
3. `flutter pub get`
4. `flutter run` (pick a device with `-d`)

### Commands

| Task | Command |
| --- | --- |
| Install dependencies | `flutter pub get` |
| Run the app | `flutter run` |
| Run tests | `flutter test` |
| Lint/typecheck | `flutter analyze` |
| Regenerate Drift code (after DB changes) | `dart run build_runner build --delete-conflicting-outputs` |

## Architecture

```
UI
 ↓
Provider / Notifier (Riverpod)
 ↓
Repository
 ↓
Database (Drift)
```

- `lib/main.dart` — entry; loads `.env`, wraps the app in a `ProviderScope`
- `lib/router/app_router.dart` — `go_router` config (single source of routes)
- `lib/data/database/` — Drift DB schema (`Categories`, `Transactions`, `TransactionItems`, `Budgets`)
- `lib/data/repositories/transaction_repository.dart` — only DB access goes through here
- `lib/providers/` — hand-written Riverpod providers wiring the repository to the UI
- `lib/ui/` — feature screens: dashboard, scanner, settings, transactions, receipts
- `lib/core/services/` — OCR (on-device + Gemini fallback), export, preferences

### Receipt OCR

Receipt scanning runs on-device or via cloud APIs:

- **iOS / macOS** — Apple Vision (text recognition)
- **Android** — Google ML Kit Text Recognition
- **Cloud fallback** — OCR.space (free API, no key needed) or Gemini (requires `GEMINI_API_KEY`)
- **Web** — only cloud APIs (OCR.space / Gemini)

All images are converted to JPEG before processing (HEIC from iOS gallery is handled automatically). Nothing is saved until the user confirms in the review dialog.

## Web version (in progress)

A separate browser app lives alongside the Flutter app: a SvelteKit frontend in
[`apps/web`](apps/web) backed by a Rust/SQLite API in [`crates/api`](crates/api).

- **Multi-user:** Argon2id passwords, revocable session cookies, and per-account data isolation
  (every table is keyed by `user_id`).
- **Dashboard:** what is left to spend this month, a daily allowance, and budget bars with a
  pace marker for today.
- **Transactions:** item-based add/edit (the amount is the item total), search, filter, sort,
  and delete.
- **Budgets:** a monthly limit per category, versioned by month so past months keep their
  history; dashboard progress counts only budgeted categories.
- **Analytics:** range presets, a daily or monthly spending chart, comparison with the
  previous period, and a category breakdown.
- **Settings:** currency symbol and light/dark theme, saved to the account.
- **Receipt scanning:** a photo is read on the server by a local OCR sidecar, with a
  configurable vision-model fallback for poor photos; the draft is reviewed before saving.

Visual direction lives in [`DESIGN.md`](DESIGN.md) and follows the Flutter Airy Blue theme.

### Web commands

The web stack has a `Makefile`; run `make` from the repository root to list targets.

| Task | Command |
| --- | --- |
| API and SPA together | `make dev` |
| Lint and type-check | `make check` |
| API and web unit tests | `make test` |
| Browser click-through | `make e2e` |
| Single deployable binary | `make build` |
| Local OCR sidecar | `make install-ocr` then `make dev-ocr` |
| Snapshot the local database | `make backup` |
| Delete the local database | `make reset-db` |

Login and registration are rate limited (10 attempts / 5 minutes per client), and
`uangku-api --backup <dir> <keep>` writes retention-managed SQLite snapshots; see
[`deploy/`](deploy/README.md).
It can be deployed as a single binary: `cargo build --features embed-web` embeds the SPA into the
API (see [ADR-0004](docs/adr/0004-embed-spa-in-api-binary.md)).
Architecture, timeline, backlog, and ADRs are in [`docs/`](docs/README.md). It does not share code
or data with the Flutter app yet (CSV import is planned).

## Definition of Done

Features are merged to `master` only after `flutter analyze` and `flutter test` pass, the README is updated, and the change is verified end-to-end.

## Licence

[GNU Affero General Public License v3.0](LICENSE). Copyright (C) 2026 Maulana Yusuf.
