# ADR-0004: Embed the SPA in the API Binary

- **Status:** Proposed
- **Date:** 2026-12-03

## Context

The web app was deployed as two artifacts: static SvelteKit files served by a web
server (Caddy) plus a reverse proxy to the Rust API. That is normal for SPAs, but
it means a deployment target needs a web server configuration, two processes,
and two artifacts to keep in sync.

The app is small (a few hundred KB of static assets), single-tenant per deployment,
and already served by one Rust process. There is no CDN requirement.

Options considered:

1. **Caddy + reverse proxy** (previous plan) — flexible, standard, but two moving parts
   and a config file that can drift from the API routes.
2. **Rust serves files from disk** (`ServeDir`) — one process, but the binary is not
   self-contained: `apps/web/build` must be shipped and kept next to it.
3. **Embed the build output with `rust-embed`** — one self-contained binary; assets are
   compiled in and immutable at runtime.
4. **Server-side rendering with `adapter-node`** — unnecessary for an app whose data is
   fetched client-side from the API; adds a Node runtime we otherwise avoid.

## Decision

Add an optional Cargo feature, `embed-web`, that compiles `apps/web/build` into the API
binary and serves it as the router fallback.

- Fingerprinted assets under `_app/immutable/` are served `immutable` for one year;
  everything else is `no-cache` so the shell updates immediately.
- Unknown paths fall back to `index.html` (client-side routing works on hard refresh).
- Unknown `/api/*`, `/health`, and `/ready` paths still return a JSON 404; the SPA never
  shadows API errors.
- The feature is opt-in, so `cargo test` and local development keep working without a
  frontend build. `npm run dev` (Vite proxy) remains the fastest loop.

Build and run:

```bash
(cd apps/web && npm ci && npm run build)
(cd crates/api && cargo build --release --features embed-web)
UANGKU_DATABASE_URL=sqlite:///var/lib/uangku/uangku.sqlite ./target/release/uangku-api
```

## Consequences

Positive:

- One artifact and one process to deploy, monitor, and restart.
- No web-server configuration, no Node at runtime, no CORS in production (same origin).
- Assets cannot drift from the API version: they are pinned at compile time.
- Same-origin cookies simplify the session model (no cross-site configuration).

Negative:

- A frontend change requires rebuilding the Rust binary (compile-time coupling).
- `cargo build --features embed-web` fails until `apps/web/build` exists; CI has a
  dedicated job that builds the web assets first.
- Binary size grows by the asset bundle (currently ~100 KB compressed).
- Not suitable if assets must be served from a CDN or updated independently of the API.

## Validation

- `cargo test --features embed-web` covers the shell, SPA fallback, immutable caching,
  content types, and JSON 404s for API paths.
- A browser run against the embedded binary (register → add transaction → dashboard →
  analytics → sign out → sign in) passes.
- Revisit if asset size grows past a few MB, if a CDN is introduced, or if the web app
  needs to ship independently of the API.
