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
| `RUST_LOG` | `uangku_api=info,tower_http=info` | Log filter |

SQLite runs in WAL mode with foreign keys on and a 5 s busy timeout.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test        # integration tests use an in-memory database
```

## Endpoints (iteration 1)

| Method | Path | Notes |
| --- | --- | --- |
| GET | `/health`, `/ready` | `/ready` verifies database access |
| GET, POST | `/api/categories` | |
| PATCH, DELETE | `/api/categories/{id}` | Delete returns `409` while transactions or budgets reference it |
| GET | `/api/transactions` | Query: `search`, `category`, `type`, `sort` (`date`\|`amount`), `direction` (`asc`\|`desc`), `limit` (1–500, default 100), `offset` |
| POST | `/api/transactions` | Parent and `items` are written atomically |
| GET, PATCH, DELETE | `/api/transactions/{id}` | `PATCH` replaces items only when `items` is sent; delete cascades |
| GET | `/api/budgets` | Category name included |
| PUT, DELETE | `/api/budgets/{category_id}` | Idempotent upsert; one budget per category |
| GET | `/api/analytics/spending?from=YYYY-MM-DD&to=YYYY-MM-DD` | Inclusive `to`; daily buckets for ≤60 days, monthly otherwise; zero-filled gaps; expense rows only; `previousTotal` for the preceding equal-length window |

JSON uses camelCase. Dates are RFC 3339 and normalized to UTC milliseconds.
Errors look like `{"error": {"code": "validation" | "not_found" | "conflict" | "internal", "message": "…"}}`.

Money is stored as `REAL` for parity with the Flutter/Drift schema. Revisit
(integer minor units) before multi-currency or accounting features.

Shopping lists, item price history, CSV import/export, receipts/OCR, and auth have tables or plans but
no endpoints yet (see [`docs/web-backlog.md`](../../docs/web-backlog.md)).
