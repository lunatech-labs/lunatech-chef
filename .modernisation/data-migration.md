# Data migration (step 4, part "data")

**Not applicable.** ADR-002 chose the same model and the **same database**: the Rust service reads and writes the legacy's PostgreSQL tables (Flyway V1..V12) as they are. There is nothing to migrate, no mapping to sign, no reconciliation of two copies. This file records why, and the constraints that replace a migration.

- **Decision:** ADR-002 ("same shape, shared database"), ADR-003 (big bang: one system acts at a time), ADR-004 (rollback = redeploy the legacy on the same database).
- **Owner and reviewer:** Matheo Brise; the agents' review (solo run).

## The four categories

| Category | Tables | What happens at the switch |
|---|---|---|
| Reference | `offices`, `dishes`, `menus`, `dishes_on_menus` | nothing: same rows, same keys |
| Master | `users` (and their opt-out and inactive flags) | nothing. The Rust service has no in-memory user cache (ADR-002): a user changed by hand in the database is seen at once |
| Transactional | `schedules`, `recurrent_schedules`, `attendances`, `external_attendances` | nothing |
| Bookkeeping | `flyway_schema_history` | nothing: read-only for the Rust service (it checks the version at start) |
| In flight | a lunch being created, an answer being sent | **cut-over freezes writes** (see `runbook/switch.md`): the legacy is stopped before the Rust service starts, so no write straddles the two |

## What replaces the migration: constraints

1. **No schema change by either system before the point of no return** (ADR-004). The Rust service never runs Flyway: at start it reads `flyway_schema_history` and **refuses to start unless the latest successful version is 12** (`chef-rs/crates/chef/src/store/mod.rs`, `EXPECTED_SCHEMA_VERSION`). The legacy's own Flyway would refuse a database whose history it does not know, so neither may add a migration.
2. **The Rust service writes only in a shape the legacy can read.** Every store function was ported from the legacy statement and its answers are compared with the legacy's golden data (202 steps); that the legacy reads back what the Rust service wrote is a design, shown only by the staging rehearsal (`runbook/rollback.md`, section 5); the shared database is what makes the rollback a redeploy. Soft deletes stay flags (`is_deleted`), `attendances_count` stays a `SMALLINT`, a NULL `is_attending` stays "not answered".
3. **One system at a time.** Both services have the same jobs (recurrent lunches, monthly mail, Slack reminders); running both would double them. At the switch the legacy is **stopped and its jobs flags are off** before the Rust service starts (`runbook/switch.md`); on rollback the order is reversed.
4. **The first writes of the Rust service are in the legacy's format already**: the same business keys (uuids made by the service, as the legacy makes them), the same `ORDER BY`, the same filters (the known defects D-1-01 to D-1-21 are kept on purpose, ADR-001).

## Checks that stand in for a reconciliation (read-only)

`smoke/db-sanity.sql` is read-only and is run **before** the switch, **right after** it and **after a rollback**: row counts per table, the schema version, and the invariants the golden data relies on (no attendance without a lunch or a user, the guest-count range, at most one guest row per lunch in normal use). A count that drops, or an invariant that breaks between two runs, is a no-go for the next step (`runbook.md`).

The **snapshot** taken right before the switch (ADR-004) is the only copy of the data from before the Rust service wrote to it: it is used only if data is corrupted, not for an ordinary rollback.

## Rehearsal

On a **copy of production data** in staging: apply `smoke/db-sanity.sql`, start the Rust service against the copy, run `smoke/smoke.sh`, use the application by hand, stop it, start the legacy against the same copy and use the application again (the rollback in miniature). The outcome is reported by the person who ran it; it is not invented here.
