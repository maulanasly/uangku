# ADR-0005: Version Monthly Budgets by Effective Month

- **Status:** Accepted
- **Date:** 2026-12-03

## Context

Budgets were a single row per `(user, category)`: the limit applied to every month.
Editing a limit therefore rewrote history: a dashboard for October changed when the
limit was updated in December, which makes month-over-month comparison dishonest.

Options:

1. **One row per category per month.** Explicit and simple, but users must re-enter
   every budget each month, and forgetting means "no budget" rather than "same as before".
2. **Effective-dated versions.** A row means "from month M onward, the limit is X".
   The limit for any month is the newest version at or before it.
3. **Store the limit on each transaction.** Couples configuration to data and cannot
   express a limit with no spending.

## Decision

Use effective-dated versions (option 2) in `budgets`:

```text
budgets(user_id, id, category_id, effective_month 'YYYY-MM', monthly_limit NULL)
UNIQUE (user_id, category_id, effective_month)
```

- `PUT /api/budgets/{category}?month=M` upserts the version effective from `M`.
- `GET /api/budgets?month=M` returns the version in force for `M` (newest ≤ `M`).
- `DELETE ...?month=M` writes a tombstone (`monthly_limit = NULL`) at `M`, so the
  budget stops from that month on while earlier months keep their history.
- Deleting a category still cascades its budget history.
- The web UI edits the month it is showing and says the change applies from that month.

## Consequences

Positive:

- Past months remain internally consistent, so trends and "previous period" comparisons
  are meaningful.
- A limit set once carries forward without monthly re-entry.
- Removing a budget is also historical: it stops from the chosen month.

Negative:

- More SQL: the effective row needs a window function (`ROW_NUMBER`) per category.
- Version history is not visible in the UI: you see the limit for a month, not when it changed.
- Tombstones accumulate (small, and cascaded away with the category).

## Validation

- API tests cover carry-forward, editing a later month without touching earlier ones,
  tombstones, invalid months, and category deletion.
- Progress now counts only budgeted categories (`budgetProgress` unit tests), so
  unbudgeted spending cannot distort the percentage.
- Revisit if budgets need per-account defaults, rollover, or a change-history screen.
