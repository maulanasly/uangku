# Uangku web

SvelteKit (Svelte 5, TypeScript) single-page app for Uangku. It talks only to the
Rust API in [`crates/api`](../../crates/api); see
[`docs/web-architecture.md`](../../docs/web-architecture.md).

## Develop

Terminal 1 — API:

```sh
cd crates/api && cargo run
```

Terminal 2 — web (proxies `/api` and `/health` to `http://127.0.0.1:8080`, override with `UANGKU_API_URL`):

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
  `cargo build --features embed-web` — one binary serves the app and `/api`.
- Production, option B: serve `build/` from Caddy/Nginx with an SPA fallback to `index.html`
  and reverse-proxy `/api` to the Rust process, so the browser stays same-origin.
- `formatMoney` mirrors the Flutter compact formatter; its tests mirror `test/money_format_test.dart`.
- Auth: `/login` and `/register` are public; every other route waits for `/api/auth/me` and
  redirects to `/login?next=…` when there is no session. Sign out lives in `/settings`.
  The SPA never stores the session token; it relies on the API's `HttpOnly` cookie.
- Budgets are month-specific: `/budgets` edits the month it shows (changes apply from that
  month onward), and the dashboard reads the version in force for the selected month.
- Pages: `/dashboard` (month navigation, budgets, pacing), `/transactions` (+ add/edit),
  `/analytics` (range presets, trend, category breakdown), `/budgets`, `/categories`, `/settings`.
- The currency symbol is a browser-local preference (`localStorage`, key `uangku.currency`),
  chosen in `/settings`; supported symbols match `PreferencesService.supportedSymbols`.
- Money display is the only place the symbol is applied; amounts are plain numbers end to end.
