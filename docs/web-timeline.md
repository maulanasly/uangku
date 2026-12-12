# Uangku Web Timeline

The original plan (2026-12-03) estimated 7 to 8 weeks for one part-time developer across
eight phases. Work was then done with an AI coding agent, so that estimate no longer
describes how the code was produced. This file records plan against outcome instead of
keeping a forecast that nothing measures.

| Phase (as planned) | Plan | Outcome |
| --- | --- | --- |
| 0. Decisions and discovery | 3 to 4 days | ADR-0001 to 0003 written; OpenAPI contract not written |
| 1. Foundation | 1 week | Done: API, SPA, migrations, CI (PR #3) |
| 2. Core data and transactions | 1.5 weeks | Done (PR #3) |
| 3. Dashboard, budgets, settings | 1 week | Done (PRs #5, #7, #8); budgets became month-versioned (ADR-0005) |
| 4. CSV migration | 3 to 4 days | Not started |
| 5. Shopping lists and analytics | 1.5 weeks | Analytics done; shopping lists not started |
| 6. Receipt workflow | 1 week | Not started |
| 7. Hardening and launch | 1 week | Partial: accounts, rate limiting, backups, deploy files; not deployed |

Not in the plan but done: multi-user accounts (PR #6), single-binary mode (ADR-0004),
the browser click-through test in CI, and `DESIGN.md`.

Before a public launch, the remaining P0 items in `web-backlog.md` are the gate, not a date.
