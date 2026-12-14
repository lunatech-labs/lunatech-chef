# ADR-004: Safety net, rollback and go/no-go

- **Status:** accepted
- **Decided by:** Matheo Brise, client decider (stated in chat)
- **Date:** 2026-12-14

## Context
The database is shared and its model is unchanged (ADR-002), so the legacy can read and write everything the Rust service writes. The switch is a big bang (ADR-003). Users and finance work around some defects by hand (RK-1-09).

## Options
| Option | You gain | You pay |
|---|---|---|
| **Keep legacy warm through the shared database, plus a snapshot** (chosen) | Rollback is a redeploy of the legacy on the same database. No data loss and no sync to build. A snapshot covers corruption | Nobody may change the schema until the point of no return |
| Restore the backup only | Simple | Writes after cut-over are lost on rollback |
| Fix forward | No rollback work | No way back |

## Decision
- **Rollback:** redeploy the legacy (`aa5c15a` or the last production commit) on the same database and environment. Take a **database snapshot right before cut-over**, to use only if data is corrupted.
- **Point of no return:** the first schema change after go-live.
- **Go/no-go criteria:**
  - 100 percent pass on the golden datasets;
  - rollback rehearsed and timed in staging;
  - production job flags known and set the same (Q-1-05);
  - the hardening checklist closed or accepted.
- **Owner of the green light:** Matheo Brise.

## Consequences
- No migration may be added by either system before the point of no return.
- Step 4 must rehearse the rollback in staging and record how long it takes.

## Instruction for task briefs
Never change the schema or write data in a shape the legacy cannot read: rollback depends on the legacy reading the shared database as is.
