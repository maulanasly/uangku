# ADR-0002: Use SQLite on the Initial VPS

- **Status:** Accepted (WAL, foreign keys, busy timeout, and backups are in place; the 2 GB / 2 CPU fit has not been measured, see WEB-063)
- **Date:** 2026-12-03

## Context

The target deployment has approximately 2 GB RAM and 2 CPU cores. Uangku is a
low-volume personal money tracker with modest transaction and write frequency.
The application needs reliable persistence without unnecessary operational
overhead.

## Decision

Use SQLite in WAL mode behind the Rust API, with one application writer process.
Store the database outside the application directory and back it up regularly.

Required operational controls:

- Foreign keys enabled
- Busy timeout
- SQL migrations
- Pre-migration backup
- Automated backup
- Restore drill before launch
- Disk-space monitoring

## Alternatives considered

### PostgreSQL

Still viable on the target VPS and preferable for high concurrency, multiple
instances, or many users. Deferred until those requirements exist.

### MySQL/MariaDB

Rejected for the initial deployment because it adds server overhead without a
clear benefit for this workload.

### Hosted database

Deferred to avoid recurring service dependency and network latency during the
initial product phase.

### libSQL/Turso

Deferred. Distributed SQLite is not required while the application has one VPS
and one service instance.

## Consequences

Positive:

- Minimal memory and CPU overhead
- Simple deployment
- Easy local development
- Straightforward backup and restore

Negative:

- One-writer concurrency model
- Horizontal scaling is not immediate
- Network filesystem storage is unsuitable
- Operational discipline is required around backups and migrations

## Reconsider when

Migrate or evaluate PostgreSQL when one or more of these become true:

- Multiple API instances are required
- Frequent write contention occurs
- There are many concurrent users
- Background jobs need independent database workers
- Reporting queries materially affect transaction performance
- SQLite restore or backup windows become unacceptable
