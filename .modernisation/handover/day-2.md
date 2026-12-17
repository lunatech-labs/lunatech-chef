# Day 2: running the service

## What runs

One process (`/app/chef` in the image), listening on `0.0.0.0:$PORT` (8080). It serves the API, the signed Slack callback and the built frontend (`frontend/build`, from its working directory). Up to three jobs run **inside** it when their flags are on (`RECURRENT_SCHEDULES_ENABLED`, `MONTHLY_REPORTS_ENABLED`, `SLACKBOT_ENABLED`, crons in Europe/Amsterdam). **Run exactly one instance**: two instances would double the jobs (the legacy had no guard either: `IMP-1-05`).

## Where to look

- **Logs** (stdout, `tracing`): `LOGLEVEL` (default INFO). A healthy start is: `Booting up!!`, `Schema at V12`, `The chef app is ready to roll`. No caller email or token is ever logged; a database failure is logged with a fixed label only.
- **`GET /health-check`**: 200, no body, no database check (it says the process is up, not that the database is).
- **The jobs**: each logs "Starting job that ..." at the start and "... job failed: <message>" on failure; a failure is logged and the loop goes on, nothing is retried (as Quartz).
- **The monthly mail**: arrives at `EMAIL_RECIPIENTS` on the 1st at 02:00 (Amsterdam), subject "Lunatech chef monthly report", attachment `report.xlsx`, about the previous month.
- **The Slack reminders**: Monday and Tuesday 10:00 (default), one message per unanswered lunch of the next four days.
- **Read-only checks**: `smoke/smoke.sh` and `smoke/db-sanity.sql`.

## Common failures

| Symptom | Likely cause | What to do |
|---|---|---|
| The service exits at start: `schema version …, expected V12` | The database is not at Flyway V12 (the service never migrates) | Do not migrate by hand. Restore the right database or roll back to the legacy (`runbook/rollback.md`) |
| The service exits at start with a missing variable | `MAILPACE_API_KEY` and the `POSTGRESQL_ADDON_*` variables are required (as the legacy's) | Set it; names are the legacy's |
| Everyone gets 401 | The token's issuer, audience or key does not match: `JWK_PROVIDER`, `JWK_ISSUER`, `JWT_CLIENT_ID`; or the realm key changed to ES512 or RSA below 2048 bits (unsupported, Q-1-14: the key is RS256 2048 now) | Compare the three variables with the realm; check the realm's JWKS |
| A few requests get 500 `Failed to resolve a JWT signing key` | The JWKS endpoint is unreachable or its refetch budget is spent (10 per minute) | Check the identity provider; cached keys keep working for 24 hours |
| A user cannot see or is not asked about lunches | They are `inactive` (the Slack sync marks people not in Slack) or opted out | `users` table flags; the sync runs only when there are reminders to send (D-1-16) |
| The monthly mail did not arrive | `MONTHLY_REPORTS_ENABLED` off, a recipient address refused (the whole mail fails and nothing is sent), the relay refused STARTTLS or the credentials | Logs: "The monthly report job failed: <reason>". Recipient rules: `domain/mail.rs` doc and `tests/fixtures/jvm/jvm-oracle-mail.json` |
| A reminder was not received | The user's email does not match a Slack member (case is ignored), the Slack token's scope, `users.list` is one page only (D-1-15) | Logs: "No Slack match for …" |
| Two monthly mails or doubled reminders | Two instances, or the legacy was started again | Stop the extra one |
| The report is empty ("No attendants") | No one said yes in that month (a lunch with only guests is left out, D-1-20), or users were deleted (their attendances are gone from past months, D-1-21) | Expected behaviour (kept defects) |

## Changing configuration

Every setting is an environment variable with the legacy's name (list in `runbook/switch.md` section B). One new optional variable, `SLACK_API_BASE_URL` (default the real Slack): a test seam, leave it unset in production.

## What not to do

No schema change, no Flyway migration, from either system, until the legacy is retired (`runbook/rollback.md`: the point of no return). Do not "fix" a kept defect in passing: each is a change in behaviour (`handover/improvement-release.md`).

## Who to ask

The decisions and their reasons are in `context/decisions/`. Behaviour questions: `rules.md` (R-1-01 to R-1-26) and `known-defects.md`; for the proof, `handover/parity-suite.md`.
