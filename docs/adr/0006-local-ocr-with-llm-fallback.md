# ADR-0006: Local OCR First, Vision Model as Fallback

- **Status:** Accepted
- **Date:** 2026-12-05

## Context

The Flutter app reads receipts on the device (ML Kit, Apple Vision) and falls back to
OCR.space or Gemini. Browsers have no on-device OCR, so the web app must choose:

1. Tesseract.js in the browser: free, images stay on the device, but a 2 to 4 MB WASM
   download and the weakest accuracy on thermal receipts.
2. A hosted OCR or document API: accurate, but every receipt leaves the server and the
   provider sets the price and the locale support.
3. A local engine on the API host plus a hosted vision model when the local result is
   unusable.

The parser is a separate problem: Flutter has 1,900 lines of heuristics for Indonesian
receipts (Rp thousands separators, PPN/PB1, diskon, Jumlah, Kembalian). Provider choice
does not remove that work; only a vision model that returns structured JSON does.

## Decision

Run RapidOCR (PaddleOCR's PP-OCR models as ONNX) as a small localhost sidecar and call it
first. When it fails or finds no total, and a provider is configured, send the image to an
OpenAI-compatible vision model and parse its JSON.

- `UANGKU_OCR_PROVIDER=auto` (default), `local`, `llm`, or `fixture`.
- `UANGKU_OCR_LOCAL_URL` points at the sidecar (default `http://127.0.0.1:8090`).
- `UANGKU_LLM_BASE_URL`, `UANGKU_LLM_API_KEY`, `UANGKU_LLM_MODEL` enable the fallback. Any
  OpenAI-compatible endpoint works, including Gemini's compatibility endpoint and a local
  Ollama.
- Every client upload is authenticated, size-capped (8 MB), sniffed by magic bytes
  (JPEG/PNG/WebP), and limited to 30 parses per hour per account.
- The parser is ported to Rust and shares the Flutter fixtures. `fixture` mode replays text
  so CI and the browser click-through never call a provider.

## Measured

- Local OCR on the fixture photos: about 0.8 s per image on one core, 8 MB cap, models
  warmed at startup.
- Lawson receipt photo, full pipeline (upload → local OCR → parse → JSON): 0.6 to 0.9 s,
  correct merchant, date, amount, discount, change, payment method, and the line item.
- The card-terminal photo is not an itemized receipt; the parser reports a reconciliation
  warning instead of pretending the numbers add up.

## Consequences

Positive:

- Receipts stay on the server by default; no per-scan cost.
- The local engine is deterministic and testable offline.
- A poor photo can still be read when a vision provider is configured.
- Provider keys stay server-side (ADR-0003), and the browser never sees them.

Negative:

- A second process (Python) to deploy and monitor, about 300 to 500 MB of memory.
- Local accuracy is lower than a vision model on crumpled or angled photos; the fallback
  exists for that reason.
- The LLM path sends the image off-host, so it is opt-in through configuration and must be
  disclosed in the UI (the scanner page says so).
- The Rust parser intentionally improves on the Dart one in two places (`Total Item` as a
  subtotal; aggregate discount rows supersede per-item discounts). The Dart parser should
  mirror these to keep parity.
