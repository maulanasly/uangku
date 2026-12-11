# Uangku Web Architecture Documentation

This directory documents the planned separate web application for Uangku.

The existing Flutter application remains the mobile/native client. The web
application is planned as a SvelteKit frontend backed by a Rust API and SQLite
on a small VPS.

## Documents

- [Architecture](web-architecture.md)
- [Timeline](web-timeline.md)
- [Backlog](web-backlog.md)
- [ADR-0001: Separate web application](adr/0001-separate-web-application.md)
- [ADR-0002: SQLite on a small VPS](adr/0002-sqlite-on-small-vps.md)
- [ADR-0003: Server-side OCR and secrets](adr/0003-server-side-ocr-and-secrets.md)
- [ADR-0004: Embed the SPA in the API binary](adr/0004-embed-spa-in-api-binary.md)
- [ADR-0005: Version monthly budgets by effective month](adr/0005-versioned-monthly-budgets.md)
- [ADR-0006: Local OCR first, vision model as fallback](adr/0006-local-ocr-with-llm-fallback.md)
- [ADR-0007: Capture receipt scans as training data](adr/0007-capture-receipt-scans-for-training.md)
- [ADR-0008: Web-only receipt clean-up, Dart port deferred](adr/0008-web-only-receipt-cleanup.md)
- [ADR-0011: Account email and CSRF tokens](adr/0011-account-email-and-csrf.md)
- [ADR-0010: Groups as shared spaces](adr/0010-groups-as-spaces.md)
- [ADR-0009: Item identity for price trends (web only)](adr/0009-item-identity-for-price-trends.md)

## Research

- [Baidu Unlimited-OCR](research/unlimited-ocr.md): evaluated and not adopted; see the note.

## Document status

These documents are planning artifacts, not implementation specifications.
Decisions marked `Proposed` must be validated before production launch.
