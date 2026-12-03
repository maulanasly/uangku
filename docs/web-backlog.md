# Uangku Web Backlog

**Status:** Proposed  
**Priority:** P0 is required for MVP; P1 is important; P2 is later

## Status

Iteration 1: WEB-001, 002, 003 (migration `0001_init.sql` creates the full Drift-equivalent schema),
004 (`.github/workflows/web.yml`), 010–015 (API), 020, 022, and the category part of 023.

Iteration 2: budgets (015 UI + `/api/budgets`), dashboard (021), analytics range presets and
breakdowns (042, 043 partially — no top-items or budget-line overlay yet), currency setting (023).
`/api/analytics/spending` mirrors the Flutter daily/monthly bucketing rule and previous-period delta.

Iteration 3: multi-user accounts — Argon2id passwords, revocable session cookies, `auth/*`
endpoints, per-user data isolation across every table and query, login/register/logout UI with a
route guard.

Iteration 4: monthly-budget fixes (a category with only a budget is deletable, budgets list in a
stable order, numeric inputs in the budgets editor), and optional single-binary deployment with
`--features embed-web` (ADR-0004).

Iteration 5: month-versioned budgets with history (ADR-0005), progress measured only
against budgeted categories, login/registration rate limiting (`429` + `Retry-After`), and
`--backup` with retention plus systemd/Caddy deployment files and a restore runbook.

Not done: WEB-005 (OpenAPI contract), theme preference, item price history (044),
everything from WEB-030 onward (CSV migration), and the remaining operations items (060–065: deployment,
backups, monitoring, rate limiting, email verification, password reset). Accounts exist, but public
registration, rate limiting, and CSRF tokens still need to land before exposure to the internet.

Known follow-ups: transaction totals are not cross-checked against item totals; money is stored as
`REAL` (see `crates/api/README.md`); analytics has no per-item breakdown; the web UI has no barcode
of parity fixtures yet (WEB-033).

## Foundation

| ID | Priority | Story | Acceptance criteria |
|---|---|---|---|
| WEB-001 | P0 | Create SvelteKit web app | App runs locally and has environment-specific configuration |
| WEB-002 | P0 | Create Rust Axum API | API starts, exposes `/health`, and returns structured errors |
| WEB-003 | P0 | Add SQLite migrations | Fresh database and upgrade path both work |
| WEB-004 | P0 | Add CI checks | Rust tests, frontend checks, formatting, and linting run in CI |
| WEB-005 | P0 | Add OpenAPI contract | Core endpoints and error responses are documented |

## Core data

| ID | Priority | Story | Acceptance criteria |
|---|---|---|---|
| WEB-010 | P0 | Manage categories | Create, edit, list, and delete categories with validation |
| WEB-011 | P0 | Create transaction | Parent transaction and line items commit atomically |
| WEB-012 | P0 | Edit transaction | Existing items are replaced safely and totals remain valid |
| WEB-013 | P0 | Delete transaction | Transaction and child items are deleted together |
| WEB-014 | P0 | Browse transactions | Search, category filter, type filter, and date/amount sorting work |
| WEB-015 | P0 | Configure budgets | One budget per category can be created, updated, and deleted |

## Web UI

| ID | Priority | Story | Acceptance criteria |
|---|---|---|---|
| WEB-020 | P0 | Responsive app shell | Navigation works on desktop and mobile browser widths |
| WEB-021 | P0 | Dashboard | Monthly totals, budget progress, and category summaries render correctly |
| WEB-022 | P0 | Transaction screens | List, add, edit, delete, and empty/error states are covered |
| WEB-023 | P1 | Settings | Categories, budgets, currency, and theme settings are usable |
| WEB-024 | P1 | Loading/error UX | All API calls expose loading, retry, and actionable error states |

## Migration and interoperability

| ID | Priority | Story | Acceptance criteria |
|---|---|---|---|
| WEB-030 | P0 | Import Flutter CSV | Existing exports import transaction items without silent loss |
| WEB-031 | P0 | Export web CSV | Exported data can be re-imported by Flutter |
| WEB-032 | P0 | Data validation report | Invalid rows are reported before commit |
| WEB-033 | P1 | Fixture parity tests | Shared fixtures verify totals and analytics against Flutter behavior |

## Shopping and analytics

| ID | Priority | Story | Acceptance criteria |
|---|---|---|---|
| WEB-040 | P1 | Shopping lists | Create, edit, check, delete, and complete lists |
| WEB-041 | P1 | Convert checked items | Checked items become one atomic transaction |
| WEB-042 | P1 | Analytics ranges | All-time, rolling, yearly, and custom ranges work |
| WEB-043 | P1 | Analytics breakdowns | Trend, category, budget, and top-item views match fixtures |
| WEB-044 | P2 | Price history | Item history and detail views are available |

## Receipt workflow

| ID | Priority | Story | Acceptance criteria |
|---|---|---|---|
| WEB-050 | P1 | Upload receipt | Server validates image type and size |
| WEB-051 | P1 | Parse receipt | OCR provider is called only by the Rust API |
| WEB-052 | P1 | Review receipt | User can edit merchant, date, category, amount, and items |
| WEB-053 | P1 | OCR failure handling | Provider errors are safe, visible, and retryable |
| WEB-054 | P2 | Receipt retention | User can delete retained receipt images |

## Operations and security

| ID | Priority | Story | Acceptance criteria |
|---|---|---|---|
| WEB-060 | P0 | VPS deployment | Single binary with `embed-web` behind TLS (or Caddy), systemd unit, environment config |
| WEB-061 | P0 | SQLite backups | Done for the API side: `--backup` + timer + restore runbook; still needs off-host copies by the operator |
| WEB-062 | P0 | Secret handling | No provider secret appears in browser assets or logs |
| WEB-063 | P0 | Resource test | App remains stable within 2 GB RAM and 2 CPU cores |
| WEB-064 | P1 | Rate limiting | Auth endpoints done (10/5 min per client); receipt/OCR endpoints pending |
| WEB-065 | P1 | Monitoring | Logs, health checks, disk usage, and backup failures are observable |

## Later backlog

- Offline web support and synchronization
- Multi-user accounts and sharing
- PostgreSQL migration if concurrency or scale requires it
- Background OCR jobs
- Full-text search
- Audit history
- Automated mobile/browser visual regression tests

## Definition of done

An item is complete when:

1. Acceptance criteria pass.
2. Automated tests cover the main behavior.
3. Errors and empty states are handled.
4. Security implications are reviewed.
5. Documentation is updated.
6. The feature passes the relevant parity test against the Flutter app.
