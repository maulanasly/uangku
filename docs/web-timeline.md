# Uangku Web Timeline

**Status:** Proposed  
**Planning assumption:** One developer, part-time, with the existing Flutter
application available as the behavior reference.

This timeline is an estimate. A phase is complete only when its acceptance
criteria and validation gates pass.

## Phase 0 — Decision and discovery (3–4 days)

- Confirm single-user versus account-based scope.
- Confirm SQLite and deployment constraints.
- Inventory Flutter behavior and CSV fixtures.
- Define API error and authentication conventions.
- Create the initial OpenAPI contract.

**Exit criteria:** ADRs accepted, scope frozen, API contract skeleton reviewed.

## Phase 1 — Foundation (1 week)

- Create SvelteKit web application.
- Create Rust Axum service.
- Add configuration loading and structured logging.
- Add health/readiness endpoints.
- Add SQLite migrations and local development commands.
- Add CI for Rust and frontend checks.

**Exit criteria:** A deployed skeleton serves the web app and passes health checks.

## Phase 2 — Core data and transactions (1.5 weeks)

- Implement categories.
- Implement transactions and transaction items.
- Implement filtering, searching, sorting, pagination if required.
- Implement atomic create/update/delete operations.
- Add repository and API tests.

**Exit criteria:** Manual transaction workflow works end-to-end and data survives
restart.

## Phase 3 — Dashboard, budgets, and settings (1 week)

- Implement dashboard totals and monthly navigation.
- Implement budgets and category management.
- Implement currency and theme settings.
- Match representative Flutter screenshots and calculations.

**Exit criteria:** Dashboard and budget results match the reference fixtures.

## Phase 4 — CSV migration and export (3–4 days)

- Implement CSV upload validation.
- Import transactions and line items atomically.
- Implement export.
- Test round-trip compatibility with Flutter-generated CSV.

**Exit criteria:** Existing exported data can be imported without silent loss.

## Phase 5 — Shopping lists and analytics (1.5 weeks)

- Implement shopping-list CRUD and checklist behavior.
- Convert checked list items into a transaction.
- Implement date-range analytics.
- Implement category, trend, budget, and item-price views.

**Exit criteria:** Analytics and list behavior pass parity tests against known
fixtures.

## Phase 6 — Receipt workflow (1 week)

- Implement image upload.
- Add server-side OCR provider integration.
- Add receipt review UI.
- Add retry and provider failure handling.
- Add retention/deletion behavior.

**Exit criteria:** A receipt can be parsed, edited, reviewed, and saved without
exposing provider credentials.

## Phase 7 — Hardening and launch (1 week)

- Add authentication if required.
- Add rate limiting and security headers.
- Configure backups and restore testing.
- Run VPS load/resource tests.
- Add monitoring and deployment documentation.
- Perform final accessibility and mobile-browser review.

**Exit criteria:** Launch checklist complete and restore drill successful.

## Estimated total

Approximately **7–8 weeks** for a focused MVP with one developer. Add
**2–4 weeks** for offline synchronization, multi-user sharing, or advanced
authentication.
