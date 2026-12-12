# ADR-0003: Keep OCR Providers Behind the Rust API

- **Status:** Proposed
- **Date:** 2026-12-03

## Context

The Flutter application currently supports local OCR and cloud fallbacks. The
planned web application cannot safely embed Gemini or other provider secrets in
browser JavaScript.

Receipt images can contain sensitive financial and personal information, so the
application also needs an explicit boundary for upload, retention, and deletion.

## Decision

The Svelte client uploads receipt images to the Rust API. The Rust API:

1. Validates size, type, and dimensions.
2. Selects the configured OCR provider.
3. Sends the image to the provider.
4. Normalizes the response into the Uangku receipt model.
5. Returns editable draft data to the browser.
6. Persists data only after user confirmation.

Provider credentials are environment variables available only to the Rust
service.

## Consequences

Positive:

- Provider credentials remain private
- Rate limiting and abuse controls are centralized
- Provider responses can be normalized
- Provider replacement does not require a frontend release

Negative:

- OCR requests consume VPS bandwidth and server resources
- The API must handle upload failures and provider timeouts
- Receipt privacy and retention policies must be documented

## Validation

Before launch, verify:

- Browser bundles contain no provider keys.
- Oversized and invalid files are rejected.
- Provider timeouts do not block the API indefinitely.
- User cancellation does not persist a transaction.
- Retained images can be deleted.
- OCR provider terms permit the intended receipt data.
