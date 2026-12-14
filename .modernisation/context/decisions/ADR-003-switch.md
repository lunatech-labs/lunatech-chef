# ADR-003: How we switch

- **Status:** accepted
- **Decided by:** Matheo Brise, client decider (stated in chat)
- **Date:** 2026-12-14

## Context
- **Size:** a small app (45 inventory items), one production instance (Q-1-05).
- **Data:** a shared database (ADR-002), so there is no data migration.
- **Golden coverage:** 24 of the 28 API, batch, file and email items, with the gaps accepted in writing at gate 1.
- **Most sensitive output:** the monthly email to finance, whose layout must be exact (E-01, B-02, run on the 1st at 02:00).
- **Slack reminders:** they run on Monday and Tuesday at 10:00 Amsterdam time (B-03).
- **Unknown:** which jobs are enabled in production (Q-1-05).

## Options
| Option | You gain | You pay |
|---|---|---|
| **Big bang** (chosen) | Simple. One cut-over. Only one system ever acts on the database and the outside world | All the risk on one day. Parity must be proven on every golden dataset first |
| Double run | Daily comparison of real outputs | Two systems on one database. The jobs and emails need a "one clock" design. Weeks of running both |
| Step by step (router) | Small increments | Two systems live together. A router to build. Little gain for 47 endpoints |

## Decision
**Big bang.** On cut-over day the legacy is stopped and the Rust service takes the same URL, the same database and the same environment.

The cut-over window is between the 2nd and the 5th of a month, after that month's report has been sent. It is never on a Monday or Tuesday morning around the 10:00 reminder run.

## Consequences
- Parity must be 100 percent on the golden datasets before go/no-go (gate 3).
- The production job flags must be known before cut-over (Q-1-05). The Rust service must start with the same flags.
- Only one system runs at a time, so neither runs in shadow mode and no "one clock" design is needed.

## Instruction for task briefs
Build for a big-bang replacement: same URL, same environment variable names, same database, and jobs controlled by the same `*_ENABLED` flags. No shadow mode is needed.
