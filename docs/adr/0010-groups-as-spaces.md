# ADR-0010: Groups as Shared Spaces

- **Status:** Accepted
- **Date:** 2026-12-10

## Context

The owner wants to share transactions and shopping lists with family, and with friends
on a trip, by inviting people. Every record belonged to one account through `user_id`.

## Decision

Records belong to a **space**. Everyone has a personal space whose id is their account
id; a group is a space with members.

- Every record table is keyed by `space_id` instead of `user_id` (migration 0007). The
  alternative, marking single transactions as shared, needs an access check in every
  query, where one miss exposes someone's records.
- **One check.** The `Space` extractor in `crates/api/src/auth.rs` reads the
  `X-Space-Id` header and refuses a space the caller is not in with `404`, the same as
  for one that does not exist. Handlers take `Space` and scope every query by its id.
  Without the header it is the personal space, so older clients are unaffected.
- **Invites** are links that work once, for 7 days, and can be cancelled. Only a hash of
  the token is stored, and it sits after the `#` so it does not reach server logs.
- **Roles.** Any member may add, edit, and delete records. Only the owner may invite,
  remove people, rename, hand over, or delete the group. A group always has one owner.
- Leaving ends access at once; what a member added stays, with their name.
- Members see each other's display name, or the start of the email, never the address.
- Each group has its own currency. Nothing is converted.
- Product matches (ADR-0009) belong to the space. Receipt scans kept for training stay
  with whoever took them.
- Open shopping lists in a group are refetched every 4 seconds. That is enough for a
  household and needs no connection handling on a small VPS.

## Changes made at the same time

- **Writers queue.** Every database transaction that writes starts with `db::write`
  (`BEGIN IMMEDIATE`). Plain `begin()` made SQLite refuse a write outright when another
  landed in between, which failed most of a simultaneous burst.
- **Shopping lists: changes to different things are all kept**, even different fields of
  one item. The same field: the last one wins. Buying the same items twice saves one
  expense; the second person sees the list as it now is.
- **Transactions: the second save is refused.** A whole form is saved at once, so the last
  one would silently undo the first. `version` counts edits, and an edit of an older one
  gets `409 stale`.

## Consequences

- A handler that takes `AuthUser` instead of `Space` and touches records is a bug. The
  test `outsiders_reach_nothing_in_a_group_or_anyone_elses_personal_space` lists every
  data endpoint; add new ones to it.
- Group spending does not count in personal totals yet, and nobody is told who owes
  whom. Both are planned: splitting bills (WEB-071) and the personal share (WEB-072).
- Web only. The Flutter app keeps its data on the phone.
