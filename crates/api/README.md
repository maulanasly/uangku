# uangku-api

Rust (Axum + SQLx + SQLite) API for the Uangku web app. See
[`docs/web-architecture.md`](../../docs/web-architecture.md).

## Run

```sh
cargo run
```

Configuration (environment variables):

| Variable | Default | Purpose |
| --- | --- | --- |
| `UANGKU_DATABASE_URL` | `sqlite://./data/uangku.sqlite` | SQLite file; created and migrated on start |
| `UANGKU_BIND` | `127.0.0.1:8080` | Listen address |
| `UANGKU_CORS_ORIGIN` | `http://localhost:5173` | Allowed browser origin (not needed behind the dev proxy / Caddy) |
| `UANGKU_SECURE_COOKIES` | unset | Set to `0` to omit `Secure` from the session cookie (plain-HTTP local testing only) |
| `UANGKU_OCR_PROVIDER` | `auto` | `auto` (local, then LLM), `local`, `llm`, or `fixture` |
| `UANGKU_OCR_LOCAL_URL` | `http://127.0.0.1:8090` | RapidOCR sidecar (see `ocr/`) |
| `UANGKU_LLM_BASE_URL` | unset | OpenAI-compatible API root, e.g. `https://api.openai.com/v1` |
| `UANGKU_LLM_API_KEY` | unset | Bearer token for that API |
| `UANGKU_LLM_MODEL` | `gpt-4o-mini` | Vision model name |
| `UANGKU_REGISTRATION` | `open` | `invite` lets people sign up only with a group invite. Any other value also closes sign-ups |
| `UANGKU_SMTP_URL` | unset | `smtps://user:password@host:465` or `smtp://user:password@host:587?tls=required`. Turns on sign-up by email, password reset, and changing address (ADR-0011). Percent-encode symbols in the password |
| `UANGKU_MAIL_FROM` | unset | Sender, e.g. `Uangku <uangku@example.com>`; required with SMTP |
| `UANGKU_PUBLIC_URL` | unset | Address of the app, for links in emails; required with email |
| `UANGKU_MAIL_DIR` | unset | Tests only: writes emails, with working links, to files instead |
| `UANGKU_SCAN_CAPTURE_DIR` | unset | Keep receipt scans as training data under this directory (see below) |
| `UANGKU_SCAN_CAPTURE_EMAILS` | unset | Comma-separated accounts whose scans are kept. Capture is off unless both are set |
| `UANGKU_OCR_FIXTURE_TEXT` / `_FILE` | unset | Used by `fixture` mode for tests and the browser click-through |
| `UANGKU_TRUST_PROXY` | unset | Set to `1` behind a proxy that overwrites `X-Forwarded-For` (Caddy does), so rate limiting sees real client addresses. Leave unset when clients reach the API directly, or they can spoof the header |
| `RUST_LOG` | `uangku_api=info,tower_http=info` | Log filter |

SQLite runs in WAL mode with foreign keys on and a 5 s busy timeout.

## Single-binary mode (serves the web app)

```sh
(cd ../web && npm ci && npm run build)
cargo run --features embed-web
```

The SPA build is embedded at compile time and served as the router fallback, so one
process serves both the app and `/api` (ADR-0004). Fingerprinted assets are cached
`immutable`; unknown non-API paths return `index.html` for client-side routing; unknown
`/api/*` paths stay JSON 404. Without the feature, the API only serves JSON (use Vite's
proxy in development).

## Receipt OCR

`/api/receipts/parse` runs the OCR pipeline and returns a draft; nothing is saved until the
client posts the reviewed transaction.

- Provider: `auto` calls the local RapidOCR sidecar (`ocr/`), and falls back to an
  OpenAI-compatible vision model when `UANGKU_LLM_*` is set and the local text has no total.
  `local` and `llm` force one path; `fixture` replays text for tests.
- Uploads are authenticated, capped at 8 MB, and typed by magic bytes, not by the declared
  content type. The per-account quota is 30 parses per hour (429 with `Retry-After`).
- The parser (`src/receipt_parser.rs`) is ported from the Flutter `ReceiptParser` and shares
  its fixtures in `tests/fixtures/receipts/text`; `tests/fixtures/receipts/*.jpg` are real
  photos used to check the local engine.
- Provider failures return `502` with a generic message; the detail is logged, never echoed.

## Training data capture

For allow-listed accounts only (`UANGKU_SCAN_CAPTURE_EMAILS`), each parse also keeps:

- the uploaded image, under `UANGKU_SCAN_CAPTURE_DIR/<user>/<yyyy-mm>/<scan>.<ext>`
  (outside the database and outside `--backup`);
- the local engine's lines with boxes and scores, and the draft shown to the user, in the
  `receipt_scans` table.

The parse response then carries a `scanId`. The scanner sends it back with the saved
transaction, plus `scanVerified: true` when the user ticks "These values match the
receipt". The saved transaction is the label, read at export time, so later edits count.
Capture failures are logged and never fail the parse; an unknown or already linked
`scanId` never blocks saving.

```sh
# writes <dir>/labels.jsonl and <dir>/images/, then exits
UANGKU_SCAN_CAPTURE_DIR=/var/lib/uangku/scans uangku-api --export-scans /tmp/uangku-scans
```

Each JSONL record has `image`, `provider`, `ocr` (sidecar response), `draft` (parser
output), `label` (the saved transaction and items, or null) and `verified`. Train on
verified records only. Images are addressed by relative keys so the store can move to
object storage without a schema change.

## Budget history

Budgets are versioned by `effective_month` (ADR-0005). Reading a month returns the newest
version at or before it, so changing a limit never rewrites past months. Deleting writes a
`monthly_limit = NULL` tombstone for that month.

## Rate limiting

`/api/auth/register` and `/api/auth/login` allow 10 attempts per 5 minutes per client and
answer `429` with `Retry-After`. Clients are identified by `X-Forwarded-For` (when behind a
proxy) or the peer address. The limiter is in-process, which is fine for a single API
instance; a second instance needs a shared store.

## Backups

```sh
# consistent snapshot via VACUUM INTO, keeps the newest N (default 7)
UANGKU_DATABASE_URL=sqlite:///var/lib/uangku/uangku.sqlite \
  uangku-api --backup /var/lib/uangku/backups 14
```

Safe while the API is running. `deploy/` has the systemd service/timer and a restore
runbook.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test        # integration tests use an in-memory database
cargo test --features embed-web   # also covers the embedded-asset fallback
```

## Endpoints (iteration 1)

Changes made with the session cookie need `X-CSRF-Token`, the `csrfToken` from signing in or
`/api/auth/me` (`403 csrf` otherwise).

Record endpoints act on the personal space, or on the group named in an `X-Space-Id` header
(`404` unless you are a member, ADR-0010).

| Method | Path | Notes |
| --- | --- | --- |
| POST | `/api/auth/register` | `{email, password}`; seeds the three default categories for the new account; sets the session cookie |
| GET | `/api/auth/config` | `{openRegistration, sendsEmail}`, without signing in |
| POST | `/api/auth/signup` | `{email, invite?}`; with email set up, replaces `register`. Always `202` |
| POST | `/api/auth/signup/finish` | `{token, password, currency?}`; makes the account and signs in |
| POST | `/api/auth/email` | `{email, password}`; sends a link to the new address |
| POST | `/api/auth/email/confirm` | `{token}`; must be signed in to the account that asked |
| POST | `/api/auth/password/forgot` | `{email}`; always `202` |
| POST | `/api/auth/password/reset` | `{token, password}`; signs in, and out everywhere else |
| POST | `/api/auth/login` | Same body; `401` with an identical message for unknown email and wrong password |
| POST | `/api/auth/logout` | Deletes the session and clears the cookie |
| GET | `/api/auth/me` | Current user with `currency` and `theme` |
| PATCH | `/api/auth/me` | `{currency?, theme?}`; currency is one of `$ Rp € £ ¥`, theme is `system`, `light`, or `dark` |
| POST | `/api/receipts/parse` | Multipart field `image` (JPEG/PNG/WebP, 8 MB), optional `purpose=list` for shopping list photos (never kept as training data). Returns `{provider, receipt, scanId}` (`scanId` is null unless training capture is on for the account) with merchant, date, amount, items, totals, reconciliation warning, and `rawText`. 30 per hour per account |
| GET | `/health`, `/ready` | `/ready` verifies database access |
| GET, POST | `/api/spaces` | The personal space, then groups by name; `POST {name, currency}` creates a group you own |
| GET, PATCH, DELETE | `/api/spaces/{id}` | Group with members, and unused invites for the owner. Owner only: `PATCH {name?, currency?}`, `DELETE` with everything in it |
| POST | `/api/spaces/{id}/owner` | `{userId}`: hand the group to a member |
| DELETE | `/api/spaces/{id}/members/{userId}` | The owner removes a member, or a member leaves |
| POST, DELETE | `/api/spaces/{id}/invites[/{inviteId}]` | Owner only. One use, 7 days; the token is returned once |
| POST | `/api/invites/preview`, `/api/invites/accept` | `{token}` |
| GET, POST | `/api/categories` | Each category has a `kind`: `expense` (default) or `income`. The seeded Salary is income |
| PATCH, DELETE | `/api/categories/{id}` | `PATCH {name?, icon?, kind?}`; changing `kind` moves its transactions to that type. Delete returns `409` while transactions or budgets reference it |
| GET | `/api/transactions` | Query: `search`, `category`, `type`, `sort` (`date`\|`amount`), `direction` (`asc`\|`desc`), `limit` (1–500, default 100), `offset` |
| GET | `/api/transactions/summary?utc_offset=` | `count`, `spent`, `received`, and the same per month, over every transaction matching the list's `search`, `category`, and `type`. `utc_offset` is minutes ahead of UTC |
| GET | `/api/transactions/similar?date&amount` | Same amount within 12 hours: likely the same purchase, whatever the shop is called |
| POST | `/api/transactions` | Parent and `items` are written atomically. An item's `discount` comes off its `total`. `type` is optional and follows the category; a conflicting `type` is `422`. Optional `scanId` and `scanVerified` link a captured receipt scan |
| GET, PATCH, DELETE | `/api/transactions/{id}` | `PATCH` replaces items only when `items` is sent, and answers `409 stale` when the optional `version` is no longer the current one; delete cascades |
| GET, POST | `/api/shopping-lists` | List summaries (open first, newest first) with `itemCount`, `checkedCount`, `estimatedTotal`; `POST {name, items?}` |
| GET, PATCH, DELETE | `/api/shopping-lists/{id}` | Detail with items in order; `PATCH {name?, completed?}`; delete cascades to items |
| POST | `/api/shopping-lists/{id}/items` | `{items: [{name, quantity?, unitPrice?, total?}]}`, appended after the last position. A priced line's total is quantity × unit price; an unpriced one keeps `total` |
| PATCH, DELETE | `/api/shopping-lists/{id}/items/{itemId}` | `PATCH {name?, quantity?, unitPrice?, total?, checked?}` (`unitPrice: null` clears it); both return the updated list |
| POST | `/api/shopping-lists/{id}/checkout` | `{itemIds, transaction}`: saves the transaction, removes those items, and completes the list when it is empty, in one database transaction. `409` if an item is gone |
| GET | `/api/analytics/top-items?from&to` | Top 5 items by spending per category, categories ranked by itemised spending. Items are grouped by name, ignoring case and spacing; income is left out |
| GET | `/api/prices?search=` | Products bought, most recently bought first, grouped by product identity (ADR-0009: brand, words, size) with the latest unit price, price per 100 ml/g, and shop. Search matches readable and printed names |
| GET | `/api/prices/trends?months=3\|6&to=YYYY-MM-DD` | Same-shop price changes between the last N months and the N before (medians, no promotions): `basket` (null under 3 products), `up`, `down`, and `outliers` beyond threefold. `to` defaults to today |
| GET | `/api/products/suggestions` | Up to 20 pairs `{name, into}` that look like one product, most bought first; never applied without an answer |
| POST, DELETE | `/api/products/merge` | `POST {name, into}` folds one product into another for this account only; `422` for different sizes, `404` unless both were bought. `DELETE ?name=` undoes it |
| POST | `/api/products/separate` | `{name, other}`: not the same, so stop suggesting the pair |
| GET | `/api/prices/history?name=` | Every purchase of one item (oldest first) with an effective unit price (total / quantity when none was recorded), latest/average/min/max, and a per-merchant comparison, cheapest latest price first, by chain. Each point carries the printed name, shop, promotion flag, and price per 100 ml/g; promotions stay out of the stats. `404` for an unknown item |
| GET | `/api/budgets?month=YYYY-MM` | Version in force for that month (default: current UTC month), with category name |
| PUT, DELETE | `/api/budgets/{category_id}?month=YYYY-MM` | Versioned write: the limit applies from that month onward; `DELETE` writes a tombstone so later months have no budget and earlier months are unchanged. Income categories are refused (`422`) and never listed |
| GET | `/api/analytics/spending?from=YYYY-MM-DD&to=YYYY-MM-DD` | Inclusive `to`; daily buckets for ≤60 days, monthly otherwise; zero-filled gaps; expense rows only; `previousTotal` for the preceding equal-length window; `received` is the income total for the range |

## Authentication

Every `/api/*` endpoint except `auth/*` requires a session and only ever sees the caller's rows.

- Passwords are hashed with Argon2id; the plaintext is never stored or logged.
- Sessions are opaque 256-bit tokens sent in an `HttpOnly; SameSite=Lax; Secure` cookie named
  `uangku_session`, valid for 30 days. Only a SHA-256 digest of the token is stored, so a database
  leak does not expose live sessions.
- API clients may send `Authorization: Bearer <token>` instead of the cookie.
- `SameSite=Lax` plus JSON-only bodies and an explicit CORS origin mitigate CSRF; a dedicated CSRF
  token is not implemented yet.
- The API stores `email` case-insensitively unique; emails are normalised to lowercase.

**Breaking change:** user scoping changed every table's primary key to `(user_id, id)` in the
initial migration. Delete any local `crates/api/data/uangku.sqlite` created before this change
(nothing has been deployed, so no data migration is provided).

JSON uses camelCase. Dates are RFC 3339 and normalized to UTC milliseconds.
Errors look like `{"error": {"code": "validation" | "not_found" | "conflict" | "internal", "message": "…"}}`.

Money is stored as `REAL` for parity with the Flutter/Drift schema. Revisit
(integer minor units) before multi-currency or accounting features.

Shopping lists, item price history, CSV import/export, receipts/OCR, and auth have tables or plans but
no endpoints yet (see [`docs/web-backlog.md`](../../docs/web-backlog.md)).
