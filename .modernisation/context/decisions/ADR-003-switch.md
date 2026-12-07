# ADR-003: How we switch: double run

- **Status:** accepted
- **Decided by:** Tanguy Serrand (tech lead and app owner), in the Claude Code session
- **Date:** 2026-12-03

## Context
- Golden coverage is 80/81, and every known bug that can be reproduced is.
- The app is small (ADR-002) and has one database. Its outputs that matter to people outside it are:
  - Slack DMs (B-03, E-02);
  - the monthly report email to finance (B-02, E-01);
  - the lunches generated every Monday (B-01).
- UUIDs are random (`parity.md`), so the two systems cannot follow the same live requests against one database.
- Two systems must never both send Slack messages or emails.

## Options
| Option | You gain | You pay |
|---|---|---|
| Big bang | Simplest, fastest | All risk on one day |
| **Double run** | Proof on real production traffic before the switch; month ends and Monday jobs seen live | Tooling for capture, replay and comparison; weeks of running two systems |
| Step by step (router) | One module at a time | Two systems live on one database for months |

How the shadow gets data:
| Option | You gain | You pay |
|---|---|---|
| **Copy of the database plus replayed traffic, nightly** | Exact comparison; production never waits on Rust | Request capture in production; UUID mapping in the replayer |
| Live mirror to its own database | Near real time | Drift during the day, heavy triage |
| Reads only on a replica | Simple | Writes, provisioning and jobs never compared |

## Decision
**Double run.**

1. **Shadow data:** every night the Rust shadow gets a copy of the production database as it was at the start of the day. It then replays the day's captured requests in order, mapping legacy UUIDs to its own. A daily report compares the responses and the resulting database rows with the legacy's, using the `parity.md` masks.
2. **Side effects, one clock:**
   - Only the legacy fires the jobs and talks to Slack and SMTP.
   - In production the Rust scheduler is off.
   - In the nightly replay, the Rust jobs run at the legacy's firing times, with Slack and SMTP pointed at recording stubs. The recorded messages are compared with what the legacy really sent.
3. **One flag to flip at cut-over:** Rust becomes primary and acts on the outside world. The legacy becomes the rollback path (ADR-004). Its jobs and Slack are **switched off**, not stubbed: its Slack base URL is hard-coded (`SlackApiClient.kt:55`).

**Open before U-12 starts** (gate 2 conditions, 2026-12-04):
- **I-1, replay clock:** how the shadow gets the "today" of the original request during the nightly replay. ADR-002 forbids a fixed date in the release binary.
- **I-2, authentication during the replay:** captured Keycloak tokens have expired by then, and Slack signatures are only valid for 300 s (`SlackInteraction.kt:25`). How do replayed requests authenticate? For example: a shadow issuer and JWKS, and a shadow signing secret.
- **I-3, owners:** production request capture (where it runs, how long it is kept), production access and config (Q-6), and the staging environment for the rollback rehearsal.

## Consequences
- Production needs a request capture: method, path, query, body, user, time. It runs in front of the legacy, at the proxy or in Clever Cloud logs. It holds personal data, so it is stored in production only, kept for a limited time, and never copied into the repository.
- The Rust backend needs a configuration switch that turns off the scheduler and points Slack and SMTP at stub URLs. After cut-over the legacy can only be **switched off** for Slack and the jobs (`SLACKBOT_ENABLED`, `MONTHLY_REPORTS_ENABLED`, `RECURRENT_SCHEDULES_ENABLED`). Its Slack base URL is hard-coded (`SlackApiClient.kt:55`), so it cannot be pointed at a recording stub; SMTP can be redirected (`application.conf:41`).
- Double-run tooling (capture, nightly copy, replayer with UUID mapping, stubs, daily report) is its own unit in `backlog.md`.
- Production access and config are still unknown (Q-6, RK-02). They must be answered before the double run starts.

## Instruction for task briefs
Exactly one system acts on the outside world. In the double run the Rust scheduler is off in production, and Slack and SMTP go to recording stubs. Every external call must be switchable by config.
