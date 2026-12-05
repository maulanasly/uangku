# Uangku web

SvelteKit (Svelte 5, TypeScript) single-page app for Uangku. It talks only to the
Rust API in [`crates/api`](../../crates/api); see
[`docs/web-architecture.md`](../../docs/web-architecture.md).

## Develop

From the repository root, `make dev` runs both servers, `make check` lints, `make test`
runs the unit tests, and `make e2e` runs the browser click-through. The manual commands
follow.

```sh
cd crates/api && cargo run
```

Terminal 2, the web app (proxies `/api` and `/health` to `http://127.0.0.1:8080`, override with `UANGKU_API_URL`):

```sh
cd apps/web
npm install
npm run dev
```

## Checks

```sh
npm run check   # svelte-check / TypeScript
npm test        # vitest
npm run build   # static SPA into build/ (adapter-static, fallback index.html)
```

## Notes

- Imports from `src/lib` use the `#lib` alias with explicit extensions (`#lib/api.js`).
- Production, option A: build the SPA and compile it into the API with
  `cargo build --features embed-web`; one binary serves the app and `/api`.
- Production, option B: serve `build/` from Caddy/Nginx with an SPA fallback to `index.html`
  and reverse-proxy `/api` to the Rust process, so the browser stays same-origin.
- `formatMoney` mirrors the Flutter compact formatter; its tests mirror `test/money_format_test.dart`.
- Auth: `/login` and `/register` are public; every other route waits for `/api/auth/me` and
  redirects to `/login?next=…` when there is no session. Sign out is in the page footer.
  The SPA never stores the session token; it relies on the API's `HttpOnly` cookie.
- Budgets are month-specific: `/budgets` edits the month it shows (changes apply from that
  month onward), and the dashboard reads the version in force for the selected month.
- `/scanner` uploads a receipt photo, shows what the server read (provider, totals, warning,
  raw text), and pre-fills the transaction form. The form keeps the printed total instead of
  deriving it from the items when the draft came from a scan.
- Pages: `/scanner`, `/dashboard` (month navigation, budgets, pacing), `/transactions` (+ add/edit),
  `/analytics` (range presets, trend, category breakdown), `/budgets`, `/categories`, `/settings`.
- Currency symbol and theme are account preferences (`PATCH /api/auth/me`), chosen in
  `/settings`; supported symbols match `PreferencesService.supportedSymbols`.
- Design: tokens, radii, contrast measurements, and the pace marker are in `../../DESIGN.md`.
- Browser test: `BASE=http://127.0.0.1:8080 npm run e2e` against `cargo run --features embed-web`
  on a fresh database (see `e2e/app.test.mjs`). The scan step needs the fixture provider:
  `UANGKU_OCR_PROVIDER=fixture UANGKU_OCR_FIXTURE_FILE=tests/fixtures/receipts/text/lawson_qris.txt`
  when starting the API from `crates/api`.
- Money display is the only place the symbol is applied; amounts are plain numbers end to end.
