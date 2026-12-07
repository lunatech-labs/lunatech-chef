# ADR-004: Safety net: keep the legacy warm

- **Status:** accepted
- **Decided by:** Tanguy Serrand (tech lead and app owner), in the Claude Code session
- **Date:** 2026-12-03
- **Owner of the go/no-go:** Tanguy Serrand (tech lead and app owner)

## Context
The target uses the same schema and the same database (ADR-002). The switch is a double run that ends with a flag flip (ADR-003).

## Options
| Option | You gain | You pay |
|---|---|---|
| **Keep the legacy warm** | Same schema and database, so the legacy restarts on the data Rust wrote: no data loss and no reverse sync | Legacy stays deployed and patched until the point of no return |
| Restore the backup | Simple | Every write after the cut-over is lost |
| Fix forward | No second system | No way back |

## Decision
- **Rollback:** keep the legacy warm. The rollback is rehearsed and timed in staging before the go-live (gate 4).
- **Point of no return** (reworded at gate 2, 2026-12-04, finding I-4): the later of:
  - 4 weeks after the cut-over;
  - one successful monthly report run (B-02, on the 1st of the month).

  All Monday B-01 runs, and all Monday and Tuesday B-03 runs, in that period must be clean, with no open parity difference. The date is written here at the cut-over.
- **Go/no-go owner:** Tanguy Serrand (tech lead and app owner).
- **Who decides the point of no return:** Tanguy Serrand (tech lead and app owner), alone. The sponsor-side names given earlier were removed at gate 2.

Rules until the point of no return (added by Tanguy Serrand after the step 2 review, 2026-12-03):
1. **Schema frozen on both sides.** No new Flyway migration in the legacy, because it migrates at boot (`Application.kt:118`, `DBEvolution.kt:8-9`) and Rust would then refuse to start. No Rust migration either, or the legacy might not start at rollback. Still to verify before the cut-over: how the legacy's Flyway 13 (default configuration, `DBEvolution.kt:8`) reacts to an applied migration it does not know in `flyway_schema_history`.
2. **Legacy frozen but ready to redeploy.** No legacy deployment in this period except a security fix. The `production` branch, the Clever Cloud app and its env vars stay intact. The rollback has been rehearsed and timed in staging.
3. **Never both in production at the same time** (one clock). Rollback means restarting the legacy: its by-email cache starts fresh. The order is:
   1. stop Rust, so its jobs stop;
   2. then start the legacy.

   Do not roll back on a Monday or Tuesday around 10:00 (Slack reminders), or on the 1st of the month around 02:00 (monthly report), or a job runs twice or not at all.
4. **Same domain.** `slackbot.publicUrl` is `https://lunch.lunatech.nl` (`application.conf:57`), and the Slack interactivity URL points to it. Cut-over and rollback switch the target behind that domain, never the URL in Slack.
5. **Fixes in this period** are made in Rust only. A bug that already existed in the legacy is logged in `known-defects.md`.
6. **After the point of no return:** the legacy app on Clever Cloud is removed, and Rust migrations are allowed.

## Go/no-go criteria (proposed by Claude, to be confirmed by the owner at gate 4)
1. 100% pass on the golden datasets in CI (gate 3).
2. Double run for at least 2 weeks, including one month end and 2 Monday jobs, with no unexplained difference in the daily reports.
3. Rollback rehearsed and timed in staging, under 15 minutes.
4. Production config known and reproduced (Q-6 answered; RK-02 closed).
5. Hardening checklist done.

## Consequences
- The Rust backend must never change the schema or write data in a form the legacy cannot read (ADR-002).
- The legacy deployment stays buildable and deployable until the point of no return.

## Instruction for task briefs
Never write anything the legacy cannot read back: same schema, same value formats, same soft-delete flags. The legacy must be able to take over the database at any moment.
