# ADR-0001: Build a Separate Svelte/Rust Web Application

- **Status:** Accepted (implemented in `apps/web` and `crates/api`)
- **Date:** 2026-12-03
- **Owners:** Uangku maintainers

## Context

Uangku currently has a Flutter application with native and browser targets.
The desired web experience should be independently deployable and better suited
to browser interaction while preserving the Flutter application for mobile.

The current Flutter web database is browser-local Drift storage. It does not
provide shared server persistence, account access, or synchronization.

## Decision

Build the web client separately:

```text
SvelteKit frontend → Rust API → SQLite
```

Keep the existing Flutter application as the mobile/native client. Reuse domain
behavior and data semantics, but do not share UI or Riverpod implementation.

## Alternatives considered

### Continue with Flutter Web

Rejected for the initial web product because it retains the existing browser
storage model and does not address server persistence or browser-specific UX
needs.

### Svelte frontend with a non-Rust backend

Deferred. Rust is selected for a small, efficient single-VPS service and strong
typing around import, transaction, and OCR boundaries.

### Rewrite all clients around shared Rust/WASM logic

Deferred. This adds build and integration complexity before the domain/API
contract is proven.

## Consequences

Positive:

- Independent web release cycle
- Better browser UX flexibility
- Server persistence is possible
- Mobile app remains stable

Negative:

- Some behavior must be implemented twice
- Parity tests are required
- API and migration work are added

## Validation

Revisit this decision after the MVP when:

- Web/mobile parity is measured with shared fixtures
- The API contract is stable
- The cost of duplicated domain logic is known
- Offline synchronization requirements are clarified
