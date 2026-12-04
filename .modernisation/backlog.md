# Delivery backlog: migration units

Ordered by dependency. Every unit is written in Rust in `rust/` (ADR-002) and proven on its golden datasets by the parity suite (U-00) before a human accepts it.

**Effort: estimates by Claude, in person-days, for the delivery lead to confirm.** They assume one engineer working with Claude. They do not include step 4 (switch) or waiting on people.

| Unit | What | Modules | Interfaces covered | Golden datasets | Size | Risk | Effort (days) |
|---|---|---|---|---|---|---|---|
| U-00 | **Parity harness and probe cases.**<br>• **Mixed replay:** the whole golden sequence in order, migrated cases to Rust, the rest to the legacy, on one local database.<br>• Normalises with the same code as `capture.py`; header names case-insensitive; tied rows compared as a multiset (gate 1 F-5); fixed clock at the capture day (RK-06).<br>• **New probe cases**, captured from the local legacy (decision 2026-12-03; list in `context/02-build.md`).<br>• Validated with every case sent to the **legacy**: 100% must pass. | none | all | all | M | medium: the harness must be right before anything else counts | 4-7 |
| U-01 | **Pilot.** Rust workspace skeleton, config from the legacy env vars, DB pool, V12 schema check, injectable clock, health check, JWT verification (401/403, no provisioning yet), the dishes CRUD, and M-05's "delete the links of a dish" (needed by the dish delete). Becomes the gold example. The S-10..S-12 screens are proven later, once the units their screens call exist. | M-12 (part), M-01 (verify part), M-04 | A-02, A-27..A-31, I-01 (verify, through the U-00 probe cases) | A-02, A-27..A-31, dish probe cases | M | low: small, well covered; side effect: hard delete of `dishes_on_menus` before the soft delete, no transaction (D-03) | 4-7 |
| U-02 | Login provisioning and users | M-01, M-02 | A-04, A-13..A-17, S-01, S-03, S-06, S-19, S-20 | A-04, A-13..A-17, S-19 | M | medium: by-email cache (D-18), D-01, D-20 | 4-6 |
| U-03 | Offices | M-03 | A-22..A-26, S-07..S-09 | A-22..A-26 | S | medium: A-23 compares status, Content-Type and valid JSON only (ADR-001); D-21 kept; other error texts literal | 2-4 |
| U-04 | Menus | M-05 | A-05, A-06, A-32..A-36, S-13..S-15 | same | M | medium: non-transactional writes, 201/500 rule | 3-5 |
| U-05 | Single schedules | M-06 | A-07, A-08, A-37..A-41, S-16..S-18 (single) | same | M | medium: date desc/asc orders, error texts A-07/A-38 | 3-5 |
| U-06 | Attendance: my lunches | M-08 | A-12, A-18, A-19, S-04 | same | S | low: D-25 duplicate rows | 1-2 |
| U-07 | Who's joining and external guests | M-09 | A-09, A-20, A-21, S-05 | same | S | low: D-04 kept | 2-3 |
| U-08 | Recurrent schedules and the Monday job | M-07 | A-10, A-11, A-42..A-46, B-01 | same, B-01 | M | medium: Quartz cron syntax, JVM-zone "today", D-05/D-06 | 3-5 |
| U-09 | Monthly report and email | M-10 | A-47, B-02, F-01, E-01, I-04, S-21 | A-47, B-02 | L | high: xlsx cell by cell with bold, `en_NL` week numbers (D-09), D-08/D-10, SMTP MIME | 5-8 |
| U-10 | Slack reminders and buttons | M-11 | B-03, E-02, E-03, A-03, I-02, I-03 | A-03, B-03 (4 runs) | L | high: activity sync order (D-29), rate limits (D-28), HMAC signature, legacy attachments | 6-10 |
| U-11 | Platform shell, the rest | M-12 | A-01, S-22, S-23, CORS, the D-02 exception path, packaging for Clever Cloud | A-01 | M | medium: unhandled-exception behaviour (D-02) | 3-5 |
| U-12 | **Double-run tooling** (ADR-003): production request capture, nightly database copy, replayer with UUID mapping, Slack and SMTP recording stubs, daily difference report | none | all, in production | production traffic | L | high: production access and config unknown (Q-6, RK-02); personal data | 8-12 |

**Total: 48-79 person-days** (estimate, for delivery to confirm).

Pilot: **U-01**. It comes right after the harness (U-00), because nothing can be proven before the harness exists. When the human accepts U-01, its code and brief become the gold example in `context/02-build.md`.

Dependencies:
- U-00 comes first, then U-01.
- U-02 to U-07 need U-01: the skeleton and the auth check.
- U-06 and U-07 need U-05: they use the schedules.
- U-08 needs U-05: the same insert path.
- U-09 needs U-05 to U-07.
- U-10 needs U-02 and U-06.
- U-11 can follow U-01 at any time.
- The screens S-xx are proven once every unit their recorded API calls need exists (`S-xx/expected/*.calls.json`).
- U-12 needs every unit, plus the answers to Q-6 and RK-02.
