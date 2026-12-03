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
- Production: serve `build/` from Caddy/Nginx with an SPA fallback to `index.html`
  and reverse-proxy `/api` to the Rust process, so the browser stays same-origin.
- `formatMoney` mirrors the Flutter compact formatter; its tests mirror `test/money_format_test.dart`.
- The currency symbol is fixed to `$` in iteration 1 (settings come later).
