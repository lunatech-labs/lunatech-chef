# Modernisation state

Kept by the lead. It changes at init, at a step change and at a gate, and at no other time. Who is doing what is in the unit files and on the branches: `/modernise status` builds the board from them. Open questions are in `questions.md`.

- **Project:** Lunatech Chef
- **Kit version:** 0.2.0 (a79b64c)
- **Base branch:** `modernisation` (cut from `master` at the baseline commit; nobody commits on it after the set-up commit)
- **Legacy code path:** `.` (whole repository)
- **Legacy stack:** Kotlin + Ktor 3.3, Ktorm, PostgreSQL, Flyway, Quartz (backend); React 19 + Redux Toolkit (Vite), React Router, React Bootstrap (frontend); Keycloak (auth); hosted on Clever Cloud
- **Can the legacy run locally:** partly (`gradle devRun` starts Postgres + Keycloak in Docker; which parts cannot run locally is `UNCONFIRMED`, see Q-1-02)
- **Baseline commit:** `aa5c15a4ce0e2c5269b303fa272d57405d1d04cd` (`master`, "Merge pull request #980")
- **Working tree clean at baseline:** yes. A local-only `docker-compose.yml` change (Postgres host port 5432 → 5433) was stashed before init and is not part of the baseline.
- **New code location:** `chef-rs/` (Cargo workspace) and `.github/workflows/chef-rs.yml`; both added to `allowPaths` in `.modernisation/guard.json` (ADR-002)
- **Target stack:** Rust (tokio, axum, sqlx/postgres, serde, jsonwebtoken, reqwest, rust_xlsxwriter, lettre, croner, hmac/sha2, chrono/chrono-tz, tracing; amendment 1: uuid, base64, tower-http, tracing-subscriber; amendment 3 (accepted at gate 3): `serde_urlencoded` not used; harness: regex, zip, quick-xml; rustls); same shape, shared database, React frontend unchanged (ADR-002)
- **Started:** 2026-12-14
- **Team:** one person (solo run). No independent human review; every gate report says so. Matheo Brise also holds the client seats: decider, business expert and operations (RK-1-08).

| Step | Status | Gate signed by | Date |
|---|---|---|---|
| 1. Understand | gate signed | Matheo Brise (client decider and Lunatech lead), with accepted gaps | 2026-12-14 |
| 2. Decide | gate signed | Matheo Brise (client decider and Lunatech lead), with accepted gaps | 2026-12-14 |
| 3. Build and prove | gate signed | Matheo Brise (client decider and Lunatech lead), with accepted gaps | 2026-12-17 |
| 4. Switch | in progress | | |

Status values: `not started`, `in progress`, `waiting for gate`, `gate signed`, `stopped`.

## Milestones

One line per step change or gate. The detail is in git, in the pull requests and in the gate reports.

- 2026-12-14 workspace initialised (independent of `origin/modernisation-trial`, see RK-1-01)
- 2026-12-14 step 1 started on `understand/split` (solo: split, lane and consolidate on one branch)
- 2026-12-14 step 1 consolidated: inventory (45) and rules (26) confirmed, parity signed, gaps accepted; waiting for gate 1
- 2026-12-14 gate 1 signed by Matheo Brise (decider and lead): continue, with criteria 3 and 8 accepted as gaps (`gates/gate-1.md`)
- 2026-12-14 step 2 started on `decide/session` (solo: decisions and plan on one branch)
- 2026-12-14 step 2 decisions taken (ADR-001..004, amendment 1), backlog and context layer 2 written, target agents specialised and confirmed; waiting for gate 2
- 2026-12-14 gate 2 signed by Matheo Brise (decider and lead): continue, with criterion 2 (no human reviewer per unit) and process exceptions accepted; conditions: target agents review the U-01 brief, re-derive the cut-over window after Q-1-05 (`gates/gate-2.md`)
- 2026-12-14 step 3 started: U-00 split into U-00a and U-00b by the lead; U-00a in progress
- 2026-12-17 step 3 built: 18 units accepted by their owner (no independent human review) and merged; the full replay (`full_replay.rs`) passes 202 of 202 (191 matched, 9 masked, 2 accepted differences); gate 3 prepared and sent back by the lead to adjust (`gates/gate-3.md`)
- 2026-12-17 adjustments done (CI ran on pull request #982, context pack and registers updated, Q-1-14 answered); gate 3 signed by Matheo Brise (decider and lead): continue, with criterion 2 and the one-person-all-seats gap accepted, ADR-002 amendment 3 accepted; Q-1-05 and Q-1-11 left open for the step 4 go/no-go (`gates/gate-3.md`)
- 2026-12-17 step 4 started on `shared/step4-start`: solo, every part (switch, rollback, hardening, go/no-go, handover) owned by Matheo Brise with the agents' review; data is not applicable (same model, shared database, ADR-002)
