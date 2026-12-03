# Uangku Web Architecture

**Status:** Proposed  
**Date:** 2026-12-03  
**Scope:** Separate web application; existing Flutter mobile app remains supported

## 1. Goals

- Provide a responsive browser experience for Uangku.
- Preserve the existing transaction, line-item, budget, shopping-list, receipt,
  analytics, and CSV behavior.
- Keep deployment compatible with a VPS with 2 GB RAM and 2 CPU cores.
- Keep provider secrets out of browser JavaScript.
- Allow a future migration from SQLite to PostgreSQL without rewriting the
  frontend.

## 2. Non-goals for the first release

- Replacing the Flutter mobile application.
- Real-time collaboration.
- Multi-region deployment.
- Horizontal scaling across multiple API instances.
- Full offline synchronization between mobile and web.
- Sharing Dart UI code with the web application.

## 3. System context

```text
Browser
  └── SvelteKit web application
        └── Rust HTTP API
              ├── SQLite database
              ├── Receipt/OCR providers
              └── Authentication/session storage
```

The browser must communicate with the application through the Rust API. It
must not connect directly to SQLite or third-party OCR services.

## 4. Components

### 4.1 SvelteKit frontend

Responsibilities:

- Routing and responsive UI.
- Form validation and user feedback.
- API client and session handling.
- Dashboard, transactions, analytics, lists, settings, and scanner flows.
- Client-side presentation calculations only.

Recommended choices:

- SvelteKit
- TypeScript
- A small API client generated from an OpenAPI contract where practical
- CSS framework or component system selected during implementation

### 4.2 Rust API

Responsibilities:

- HTTP routing and authentication.
- Request validation and authorization.
- Transactional writes.
- Domain rules and analytics queries.
- CSV import/export.
- Receipt upload and OCR orchestration.
- Error mapping and structured logging.

Recommended choices:

- Axum
- SQLx
- Serde
- `tracing`
- `tower-http`
- `argon2` or an external identity provider if accounts are introduced

The API should expose repositories/services rather than allowing handlers to
contain SQL and business rules directly.

### 4.3 SQLite

SQLite is the initial production database because the expected workload is
small and the VPS is resource constrained.

Required configuration:

- WAL journaling
- Foreign keys enabled
- Busy timeout configured
- Explicit migrations
- A single application writer process
- Backups before migrations and on a regular schedule

The SQLite file should live outside the application source tree, for example:

```text
/var/lib/uangku/uangku.sqlite
```

### 4.4 Accounts and sessions

The application is multi-user.

- Each account owns its own categories, transactions, items, budgets, and lists. Every table carries
  a `user_id` and its primary key is `(user_id, id)`, so Flutter-compatible ids such as `cat_food`
  can repeat per account and new accounts are seeded with the same defaults.
- Passwords are Argon2id hashes. Sessions are opaque 256-bit tokens in an `HttpOnly`, `SameSite=Lax`,
  `Secure` cookie; only a SHA-256 digest of the token is stored. Sessions expire after 30 days.
- Every `/api/*` route except `auth/*` requires a session and is scoped to `user_id` at the query
  level, never by trusting a client-supplied id.
- `SameSite=Lax`, JSON-only request bodies, and an explicit CORS origin are the CSRF baseline.
  A per-session CSRF token is required before the cookie is accepted from other origins.
- Registration is open. Before a public launch, add email verification, rate limiting, and a
  password reset flow (AGENTS: WEB-064, WEB-065).

### 4.5 OCR service

Receipt images are uploaded to the Rust API. The API selects the configured
provider and stores only the result needed by the review flow unless the user
explicitly chooses to retain the image.

Provider credentials are server-only environment variables.

## 5. Domain model

The initial web schema mirrors the Drift schema in
`lib/data/database/tables.dart`:

- `categories`
- `transactions`
- `transaction_items`
- `budgets`
- `shopping_lists`
- `shopping_list_items`

Important invariants:

- Transaction item writes are atomic with their parent transaction.
- Transaction items are deleted when a transaction is deleted.
- Shopping-list items are deleted when a list is deleted.
- A budget is a versioned monthly limit: one row per category per effective month, and
  the limit for a month is the newest row at or before it (ADR-0005). Tombstones
  (`monthly_limit IS NULL`) stop a budget from a month onward without rewriting history.
- Imported transactions are validated before insertion.
- Money values are stored as numeric values with a documented precision policy.

## 6. API boundaries

Initial resource groups:

```text
GET/POST/PATCH/DELETE /api/categories
GET/POST/PATCH/DELETE /api/transactions
GET/PUT/DELETE        /api/budgets
GET/POST/PATCH/DELETE /api/shopping-lists
POST                  /api/receipts/parse
GET/POST              /api/export and /api/import
GET                   /api/analytics
```

The exact route format and response envelope should be finalized in an
OpenAPI document before frontend implementation reaches feature-complete
status.

## 6.1 Abuse protection

- Registration and login share a per-client limit of 10 attempts per 5 minutes,
  returned as `429` with `Retry-After`. The limiter is in-process (single API
  instance), keyed by `X-Forwarded-For` when behind a proxy, otherwise the peer address.
- Limits live in `crates/api/src/rate_limit.rs`; the same limiter is intended for the
  receipt upload endpoint.
- A reverse proxy in front of the API should also enforce a coarse request rate and a
  body-size limit, so the Rust process is not the only line of defence.

## 7. Deployment

Two supported shapes, both single-VPS:

**A. Embedded (recommended)** — one self-contained binary (see ADR-0004):

```text
Rust process (--features embed-web)
  ├── embedded SPA assets
  ├── /api
  └── /var/lib/uangku/uangku.sqlite
```

```bash
(cd apps/web && npm ci && npm run build)
(cd crates/api && cargo build --release --features embed-web)
```

**B. Caddy + reverse proxy** — when assets should be updated or cached independently:

```text
Caddy
  ├── static SvelteKit assets
  └── reverse proxy /api → Rust process

Rust process
  └── /var/lib/uangku/uangku.sqlite
```

Shape A removes the web-server config and Node at runtime but couples the asset
release to the API build; shape B keeps them independent at the cost of another
process to operate.

Operational requirements:

- HTTPS
- Systemd service or equivalent process supervisor
- Application logs with rotation
- Health endpoint: `GET /health`
- Readiness endpoint that verifies database access
- Nightly backup (`uangku-api --backup <dir> <keep>`, consistent `VACUUM INTO` snapshot
  with retention), copied off the host
- Backup restore test before launch and after major changes
- Migration rollback procedure documented

`deploy/` contains a systemd unit, a backup service and timer, an optional Caddyfile, and
a deployment/restore runbook.

## 8. Security baseline

- No Gemini, OCR, database, or signing secrets in Svelte/browser bundles.
- HTTPS-only production traffic.
- Secure, HttpOnly, SameSite cookies if cookie sessions are used.
- Request body and image-size limits.
- MIME-type and image validation.
- Rate limiting on authentication and OCR endpoints.
- Parameterized SQL only.
- Structured audit logging for destructive operations.
- CORS restricted to the deployed web origin.

## 9. Data migration

The existing Flutter application already supports CSV export including line
items. The first migration path should be:

```text
Flutter export CSV → Web import validation → SQLite transaction
```

The import process must produce a validation report and must not partially
import a malformed file unless partial import is explicitly selected.

## 10. Validation gates

Before production launch, validate:

1. Existing CSV exports round-trip through the web importer.
2. Transaction and item totals remain consistent.
3. Analytics match the Flutter implementation for shared fixtures.
4. SQLite backup restoration works on a clean VPS.
5. OCR provider failures return safe, actionable errors.
6. The application remains responsive within the VPS resource budget.
7. Browser bundles contain no provider secrets.

## 11. Open questions

- Is the web app single-user or account-based at launch?
- Should web and mobile share one synchronized account database?
- Should receipt images be retained, and for how long?
- Is OCR allowed to send receipt data to third-party providers?
- What maximum transaction and image history should be supported?
- Is offline web access required after the first release?
