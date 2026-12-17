# The improvement release: kept defects and improvement backlog, ordered

From `known-defects.md` (21 defects kept on purpose, ADR-001) and `improvement-backlog.md` (28 items). Typed and ordered by the preparers; **the client's decider and the lead set the final order at handover** (`improvement-backlog.md`: "priority is a suggestion"). Every item below **changes observable behaviour or the schema**, so each is its own change, proven by a new test that names it; none may be slipped into another change.

**Constraint on all of them:** no schema change (a unique key, an index, a column) before the legacy application is retired (`runbook/rollback.md`: the point of no return). Items marked *schema* wait for that.

## Wave 1: security, first (do these before anything else)

| Item | What | Type |
|---|---|---|
| D-1-14 | Anyone signed in reads another person's attendances and sets any lunch's guest count: check ownership on `GET /attendancesWithScheduleInfo/{useruuid}` and `PUT /externalAttendances/{uuid}` | security |
| D-1-17 | A deleted user who logs in again is found by email and stays deleted but is still let in: refuse a deleted user (`store::users::by_email`) | security |
| D-1-11 | Errors return the exception or database message in the body (and `POST /offices` a serialised exception): a generic body, details only in the logs | security |
| D-1-18 | A 401 logs the frontend out but keeps the Keycloak session; logout does not end it | security (frontend) |
| IMP-1-21 | Mail: `Tls::Required` on 587 so the API key is never sent in clear | security |
| IMP-1-22 | Keycloak JWKS client timeouts, negative cache for unknown `kid`s | security |
| IMP-1-23 | A body size cap | security |
| IMP-1-24 | `cargo audit` in CI; replace the unmaintained `chrono` and `chrono-tz` | security, debt |
| IMP-1-25 | Security headers (check a CSP against the Keycloak redirect) | security |
| IMP-1-28 | The index of the above | security |

## Wave 2: data safety and correctness

| Item | What | Type |
|---|---|---|
| D-1-13 | Multi-step writes without a transaction (`POST /schedules`: the lunch, one attendance per user, the guest row; the recurrent job; menu and dish writes): a failure leaves half a lunch | data quality |
| D-1-12 | `PUT /users/{uuid}` without `optOutLunches` resets it; `PUT /dishes/{uuid}` without a flag resets it | data quality |
| D-1-09, D-1-19, D-1-10 | The recurrent job's window and its handling of deleted menus and offices; enrolment into cancelled lunches | data quality |
| D-1-20, D-1-21, D-1-07 | The report leaves out a lunch where nobody said yes (guests too); deleting a user rewrites past reports; the report merges two lunches of a city on one day | data quality |
| IMP-1-02 | Unique keys: attendances (lunch, user), `dishes_on_menus`, case-insensitive user email (*schema*) | data quality |
| IMP-1-04, D-1-03, D-1-08 | One explicit time zone for jobs, deletes, enrolment, the frontend; the report's week numbers carry no year and depend on the locale | improvement |

## Wave 3: operations

| Item | What | Type |
|---|---|---|
| IMP-1-05 | Jobs: a single-instance guarantee, a missed-run policy, shutdown | operations |
| IMP-1-17 | A test of `main.rs` (the start, the three job wirings, the abort) | debt |
| IMP-1-18 | A test of the mail's TLS path against a local server with a test CA | operations |
| IMP-1-06 | Config names (`SENDGRID_PORT`, `SLACK_USER_TOKEN`): clean up, make the mailer optional when reports are off | operations |
| IMP-1-20, D-1-15 | Slack: page through `users.list` (people beyond the first page are marked inactive); honour charsets | improvement |
| D-1-16 | The Slack sync runs only when there are reminders to send | improvement |

## Wave 4: performance, debt, the frontend

| Item | What | Type |
|---|---|---|
| IMP-1-01 | N+1 queries in the "with info" views and the menu listing | performance |
| IMP-1-13, -14, -15, -16 | The Rust code's own debt: one lunch/menu/office lookup, one filter parser, one `INSERT INTO attendances`, a job-start helper | debt |
| IMP-1-19, IMP-1-26, IMP-1-27 | `spawn_blocking` for the workbook, non-ASCII recipients; image digests; user uuid in the job logs | performance, security |
| IMP-1-12 | The text of database errors is the driver's (sqlx, not pgjdbc): revisit only if a client parses them | data quality |
| D-1-01, D-1-02, D-1-04, IMP-1-08, -09, -10 | The frontend: a missing import that throws on a successful tick, no rollback of a failed checkbox, the wrong error shown, no delete confirmation, remounting pages, dead code | frontend |
| IMP-1-07 | Update `CLAUDE.md` (React 19 and Vite, not React 18) | debt |
| IMP-1-03 | The legacy's unbounded user cache: **resolved by design** (the Rust service has none, ADR-002) | — |

Done, so not listed: `IMP-1-11` (the configurable Slack base URL, built in U-09), `IMP-1-03` (see above). Shorthand above: `IMP-1-13, -14, -15, -16` and `-08, -09, -10` are the items of those numbers.

Not listed because they are recorded decisions, not defects: D-1-05 (the base64 body of `/reports`, the frontend decodes it) and D-1-06 (the mail's attachment type `application/vnd.ms-excel`) are format choices to revisit with the frontend and the finance team.
