# Training outline for the client team (half a day, hands-on)

**Audience:** the people who will run and change Lunatech Chef. No Rust knowledge assumed for the first three parts.

1. **What changed and what did not (30 min).** The frontend, the database and the URLs are the same; the backend is a Rust service in a Docker container. Same environment variables. The legacy stays stopped but available for the first weeks. Walk through `handover/final-report.md`.
2. **Operating it (45 min).** The Clever Cloud application, its logs, `GET /health-check`, the three jobs and their flags, the monthly mail and the Slack reminders; the common failures table of `handover/day-2.md`; the read-only smoke script. Exercise: read the logs of a staging start; break a variable and read the failure.
3. **The go-live and the way back (45 min).** `runbook.md`, `runbook/switch.md`, `runbook/rollback.md`: who decides, the point of no return, the snapshot. Exercise: the rollback in staging with a stopwatch.
4. **What "the same" means (30 min).** Parity, the golden data, the masks and accepted differences (`parity.md`), the kept defects and why they were kept (ADR-001). Exercise: find a kept defect in the application (D-1-12: a partial update resets a flag) and read its entry.
5. **Running the proof (45 min).** `verify.sh`, the replay of the 202 steps, one unit's replay, a JVM oracle. Exercise: run `verify.sh`; change one text in a handler and see the test that names the rule fail.
6. **Changing the service (60 min, for developers).** The layers and the architecture test (`context/02-build.md`), the gold example (U-01 offices), how a change is proven (a test first, see it fail, break-it), the guard that protects the legacy, and why a defect fix is a documented decision. Exercise: add a test for D-1-17 that documents it, without fixing it.
7. **The first improvement release (15 min).** `handover/improvement-release.md`: the four security-relevant defects first.

**Materials:** this pack, a staging environment with a copy of the data, two Keycloak accounts (admin and normal).
