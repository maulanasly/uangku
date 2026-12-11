# Uangku Web Backlog

**Priority:** P0 is required before a public launch; P1 is important; P2 is later.
**State:** Done, Partial (what is missing is named), or Open. Git history and the PRs record
when each item landed; this file only records where things stand.

No item meets point 6 of the definition of done yet: there are no shared Flutter parity
fixtures (WEB-033). "Done" below means points 1 to 5.

## Foundation

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-001 | P0 | SvelteKit web app | Runs locally with environment-specific configuration | Done |
| WEB-002 | P0 | Rust Axum API | Starts, exposes `/health` and `/ready`, returns structured errors | Done |
| WEB-003 | P0 | SQLite migrations | Fresh database and upgrade path both work | Done (`0001`, `0002`) |
| WEB-004 | P0 | CI checks | Rust, frontend, embedded build, and browser click-through run in CI | Done |
| WEB-005 | P0 | OpenAPI contract | Core endpoints and error responses are documented | Open (endpoint tables live in `crates/api/README.md`) |

## Core data

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-010 | P0 | Manage categories | Create, rename, list, and delete with validation | Done |
| WEB-011 | P0 | Create transaction | Parent and line items commit atomically | Done |
| WEB-012 | P0 | Edit transaction | Items are replaced safely; the amount is the sum of items when items exist | Done (the API does not yet reject an amount that differs from the item sum) |
| WEB-013 | P0 | Delete transaction | Transaction and items are deleted together | Done |
| WEB-014 | P0 | Browse transactions | Search, category filter, and date/amount sorting work | Done |
| WEB-015 | P0 | Configure budgets | Monthly limits per category, versioned by month (ADR-0005) | Done |

## Web UI

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-020 | P0 | Responsive app shell | Navigation works at desktop and 375px widths | Done |
| WEB-021 | P0 | Dashboard | Left to spend, pace, per-budget bars, unbudgeted spending | Done |
| WEB-022 | P0 | Transaction screens | List, add, edit, delete, with empty, loading, and error states | Done |
| WEB-023 | P1 | Settings | Currency and theme saved to the account | Done |
| WEB-024 | P1 | Loading and error states | Each state names the cause and the next action | Done |
| WEB-025 | P1 | Design direction | `DESIGN.md` exists and the UI follows it | Done (favicon still the browser default: needs the real app icon) |

## Migration and interoperability

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-030 | P0 | Import Flutter CSV | Existing exports import with items and no silent loss | Open |
| WEB-031 | P0 | Export web CSV | Exported data can be re-imported by Flutter | Open |
| WEB-032 | P0 | Import validation report | Invalid rows are reported before commit | Open |
| WEB-033 | P1 | Parity fixtures | Shared fixtures verify totals and analytics against Flutter | Open |

## Shopping and analytics

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-040 | P1 | Shopping lists | Create, edit, check, delete, and complete lists | Done (`/lists`; items can also be read from a photo) |
| WEB-041 | P1 | Convert checked items | Checked items become one atomic transaction | Done (`POST /api/shopping-lists/{id}/checkout`) |
| WEB-042 | P1 | Analytics ranges | All-time, rolling, yearly, and custom ranges | Done |
| WEB-043 | P1 | Analytics breakdowns | Trend and category views; top items per category | Done ("What do I buy most?" on Analytics) |
| WEB-044 | P2 | Price history | Item history and detail views | Done (`/prices`, with a per-merchant comparison) |
| WEB-045 | P1 | Product matching | Abbreviated and misspelled receipt names group as one product; prices compare per 100 ml or 100 g; promotions are flagged; shops compare by chain; confirmed matches are remembered per account | Done (rules and per-account confirmations, ADR-0009) |
| WEB-046 | P1 | Price trends | Same-shop price changes, items that went up or down, and a personal basket figure | Done (Analytics and item pages, ADR-0009) |
| WEB-056 | P2 | Port item identity to Flutter | `lib/` groups items with the same rules and dictionaries as `crates/api/src/item_names.rs`, with the same unit cases | Open (deferred by the owner, ADR-0009) |

## Groups

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-070 | P1 | Groups | Share transactions, lists, and budgets by invite link; personal records stay private | Done (ADR-0010) |
| WEB-071 | P1 | Split bills | Who paid, equal or custom shares, and who owes whom | Open |
| WEB-072 | P2 | Personal share | A member's share of group spending shows in their own totals, counted once | Open |

## Receipt workflow

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-050 | P1 | Upload receipt | Server validates image type and size | Done (8 MB, magic-byte sniffing) |
| WEB-051 | P1 | Parse receipt | The OCR provider is called only by the Rust API | Done (`auto`: local sidecar, then LLM) |
| WEB-052 | P1 | Review receipt | Merchant, date, category, amount, and items are editable | Done |
| WEB-053 | P1 | OCR failure handling | Provider errors are safe, visible, and retryable | Done (502/503/429 with copy; retry button) |
| WEB-054 | P2 | Receipt retention | Retained receipt images can be deleted | Open (v1 stores no image) |
| WEB-055 | P2 | Port the receipt clean-up to Flutter | `lib/` applies the same chain names and non-item filtering as `crates/api/src/receipt_enrich.rs`, with the same unit cases; the `AGENTS.md` exception is removed | Open (deferred by the owner, ADR-0008) |

## Operations and security

| ID | Priority | Story | Acceptance criteria | State |
|---|---|---|---|---|
| WEB-060 | P0 | VPS deployment | Binary, systemd unit, TLS proxy, environment config | Partial (files in `deploy/`; never deployed) |
| WEB-061 | P0 | SQLite backups | Scheduled snapshots, retention, restore drill, off-host copy | Partial (snapshots, photos, `--verify-backup`, and `make pull-backups` exist; never run against a server) |
| WEB-062 | P0 | Secret handling | No provider secret in browser assets or logs | Open (no providers wired yet) |
| WEB-063 | P0 | Resource test | Stable within 2 GB RAM and 2 CPU cores under a stated load | Partial (release build limited to one CPU core, 180,000 transactions: 200 active people use 29% of it, p99 under 150 ms, no errors; API peaks at 77 MB, OCR at 934 MB; not yet on the real server) |
| WEB-064 | P1 | Rate limiting | Auth endpoints limited per client; OCR endpoint limited | Done (auth per IP, OCR 30/hour per account) |
| WEB-065 | P1 | Monitoring | Logs, health, disk usage, and backup age are observable | Partial (health endpoints and logs; no alerting) |
| WEB-066 | P0 | Email verification | An account is made only once its email is proven | Done (ADR-0011; needs `UANGKU_SMTP_URL`) |
| WEB-067 | P0 | Password reset | A user can reset a forgotten password by email | Done (ADR-0011; needs `UANGKU_SMTP_URL`, otherwise `--set-password`) |
| WEB-068 | P1 | CSRF token | Mutating requests carry a per-session token | Done (ADR-0011) |

## Later

- Offline web support and synchronization
- Sharing data between accounts
- PostgreSQL if concurrency or scale requires it
- Background OCR jobs
- Full-text search
- Audit history

## Definition of done

1. Acceptance criteria pass.
2. Automated tests cover the main behavior.
3. Errors and empty states are handled.
4. Security implications are reviewed.
5. Documentation is updated.
6. The feature passes the relevant parity test against the Flutter app.
