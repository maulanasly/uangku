# AGENTS.md

> **Snapshot repository.** This is an older open-source version (AGPL-3.0), updated from a
> private repository in one direction. Pull requests are not accepted (CONTRIBUTING.md).
> The web app and API (`apps/web`, `crates/api`, `ocr/`) move forward with each update. The
> Flutter app (`lib/`, `android/`, `ios/`) is **frozen**: it is no longer developed or kept in
> step, so rules below that ask to change the Dart and Rust parsers together no longer hold.

Flutter personal money tracker app (`uangku`). Dart SDK >=3.2.0 <4.0.0.

## Commands

- `flutter pub get` — install deps
- `flutter run` — run app (pick a device with `-d`)
- `flutter test` — run tests; single file: `flutter test test/widget_test.dart`
- `flutter analyze` — lint/typecheck (uses `flutter_lints` + custom rules below)
- `dart run build_runner build --delete-conflicting-outputs` — regenerate Drift code (`lib/data/database/database.g.dart`). **Required after editing `tables.dart` or `database.dart`.**
- `dart run build_runner watch --delete-conflicting-outputs` — autogen during DB work

Run order when changing DB schema: edit tables -> `build_runner build` -> `flutter analyze` -> `flutter test`.

## .env is required

`lib/main.dart` calls `dotenv.load(fileName: ".env")` before `runApp`. `.env` is gitignored and **not** committed. The app will crash on launch without it. Scanner feature (`GeminiService`) needs:

```
GEMINI_API_KEY=<your key>
```

There is no `.env.example`; create `.env` manually before running.

## Architecture

- `lib/main.dart` — entry; loads `.env`, wraps app in `ProviderScope`
- `lib/router/app_router.dart` — `go_router` config (single source of routes)
- `lib/data/database/` — Drift DB. `database.dart` declares `AppDatabase` (`part 'database.g.dart'`); `tables.dart` defines `Categories`, `Transactions`, `TransactionItems`, `Budgets`, `ShoppingLists` + `ShoppingListItems` schema; `connection/` uses conditional import (`native.dart` vs `web.dart`) for platform-specific SQLite open. `schemaVersion == 5`; `migration` seeds 3 default categories on create only.
- `lib/data/repositories/transaction_repository.dart` — only DB access goes through here
- `lib/providers/` — Riverpod 3 providers wiring repo to UI. Providers are hand-written (`Provider`/`StreamProvider`/`FutureProvider`/`NotifierProvider`), **not** `@riverpod`-generated.
- `lib/core/services/gemini_service.dart` — receipt OCR via `google_generative_ai` (model `gemini-1.5-flash`). Has separate `parseReceiptFromBytes` for web; `parseReceiptFromImage` throws on web.
- `lib/ui/` — feature screens: `dashboard`, `scanner`, `settings`, `transactions`

## Web version (separate from Flutter)

- `crates/api`: Rust Axum + SQLx + SQLite API. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (run inside `crates/api`). sqlx 0.9 rejects dynamically built SQL strings except via `QueryBuilder`.
- `apps/web`: SvelteKit 3 / Svelte 5 SPA. `npm run check`, `npm test`, `npm run build` (run inside `apps/web`). Import `src/lib` via `#lib/<file>.js` (explicit extension required).
- CI is split by path: `.github/workflows/web.yml` runs only for `apps/web/**` and `crates/**`; `build.yml` (Flutter Android/iOS) skips PRs that only touch web, `crates/**`, `deploy/**`, `docs/**`, `ocr/**`, the root `Makefile`, or `*.md`. Keep those `paths` / `paths-ignore` lists in sync when adding directories.
- For any UI work in `apps/web`, read `DESIGN.md` first: palette tokens (with measured contrast), radii, the pace-marker motif, and copy rules (no em dashes, states name cause and next action). Don't add colours outside its tokens.
- Records belong to a space, personal or group (ADR-0010). API handlers that touch records take `auth::Space`, never `AuthUser`, and scope every query by `space_id`; add new data endpoints to the outsider test in `crates/api/tests/spaces.rs`.
- Start every database transaction that writes with `db::write`, never `pool.begin()`, and read what it depends on inside it. Group members write at the same time: cover it in `crates/api/tests/concurrency.rs`.
- Changes made with the session cookie need `X-CSRF-Token` (ADR-0011): in the web app go through `#lib/api.js`, never bare `fetch`. Nothing but an email may reveal whether an address has an account.
- Receipt OCR: `crates/api/src/receipt_parser.rs` is a port of `lib/core/utils/receipt_parser.dart`. Change both together and keep `crates/api/tests/fixtures/receipts/text` in sync with `test/fixtures`. Provider code is `crates/api/src/ocr.rs`; the local engine is the Python sidecar in `ocr/`.
- Exception (ADR-0008): `crates/api/src/receipt_enrich.rs` runs after the parser on the web only (chain names from company names and hotlines, dropping terminal and header lines read as items). Its Dart port is deferred (WEB-055); don't fold it into `receipt_parser.rs`, and add new chain clues there with a test.
- Exception (ADR-0009): `crates/api/src/item_names.rs` (product identity: brands, abbreviations, sizes, promotions) is web-only; its Flutter port is WEB-056. Add a brand or abbreviation only with a test, and only when it is unambiguous on every receipt.
- A root `Makefile` wraps the web stack: `make dev` (API + SPA), `make check`, `make test`, `make e2e` (builds the embedded binary, starts it with the fixture OCR provider, runs the browser test, stops it), `make build` (release binary with the SPA embedded), `make install-ocr`, `make dev-ocr`, `make backup`, `make reset-db`. Prefer it over retyping the commands below.
- Browser click-through, by hand: start the API with `--features embed-web` on a fresh database, then `BASE=http://127.0.0.1:8080 npm run e2e` in `apps/web`. Set `UANGKU_MAIL_DIR` and `UANGKU_PUBLIC_URL` on the server and `MAIL_DIR` on the test to cover email too. The scan step needs `UANGKU_OCR_PROVIDER=fixture UANGKU_OCR_FIXTURE_FILE=tests/fixtures/receipts/text/lawson_qris.txt` (paths relative to `crates/api`). It registers and signs in several times, so restart the server between runs or the login rate limit (10 per 5 minutes) trips.
- The root `web/` directory belongs to Flutter web; don't put the Svelte app there. Plan and ADRs are in `docs/`.

## Lint rules that bite

`analysis_options.yaml` enforces `require_trailing_commas`, `avoid_print`, and `prefer_const_*`. Multi-line collections/calls need trailing commas or `flutter analyze` fails. Don't use `print`; use a logger/debug.

## Tests

Only `test/widget_test.dart` (smoke test pumps `UangkuApp` inside `ProviderScope`). It exercises the real DB and router, so it needs a Flutter test environment that can open native SQLite; do not assume it's hermetic.