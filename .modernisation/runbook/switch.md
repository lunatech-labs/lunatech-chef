# Switch runbook: big bang (ADR-003)

**Status: written, not rehearsed.** Nothing in this file has been run on Clever Cloud. The Clever Cloud commands are the `clever` CLI's names from memory of its documentation: **check each one in staging** (`clever <command> --help`) before the go-live. Owner: Matheo Brise (packaging and deploy, ADR-002), the agents' review. Never run any of it against production without the go/no-go of `../runbook.md`.

- **Decision:** ADR-003 big bang: on the day the legacy is stopped and the Rust service takes the same URL, the same database and the same environment. Only one system acts on the database and the outside world at a time: no shadow mode, no "one clock". **Window:** between the 2nd and the 5th of a month, **after that month's report mail has been sent**, never on a Monday or Tuesday morning around the 10:00 Slack reminder run.
- **Packaging (decision of 2026-12-17):** a **new** Clever Cloud application of type Docker, built from `chef-rs/Dockerfile` (`CC_DOCKERFILE=chef-rs/Dockerfile`), with the same add-ons linked and the same environment variables. The legacy application stays as it is, **stopped, not deleted** (the rollback: `rollback.md`). The domain moves from one application to the other at cut-over.
- **Rollback:** ADR-004, `rollback.md`. **Point of no return:** the first schema change after go-live.

## A. Weeks before (preparation, nothing touches production data)

1. **Answer Q-1-05 and Q-1-11** (`questions.md`): which jobs are enabled in production, with which crons, and the exact `EMAIL_RECIPIENTS`; the Slack token type, scopes and workspace size. Read them from the legacy application's environment (`clever env -a <legacy app>`; **never paste a secret into the repository or the chat**: the names and the non-secret values only). The Rust service must start with the **same** flags (ADR-003).
2. **Staging** (an application of the same kind and its own copy of the database; the copy of production data is made by the person who owns it, without personal data leaving the client's environment): create the Docker application, link a **copy** database add-on, set the environment (below), deploy, and run the rehearsal of `../runbook.md` (the whole of this file, `smoke/smoke.sh`, `smoke/db-sanity.sql`, the rollback of `rollback.md`, with the timings written down).
3. **Verify the packaging in staging**: the image builds on Clever Cloud (the Rust build takes several minutes: check the build limit of the plan), the container starts, "Schema at V12" and "The chef app is ready to roll" are in the logs, the CA certificates are present (Slack and the mail relay are reached over TLS: **the TLS path of the mail has never been run, gate 3 condition**: send the monthly mail once from staging to a mailbox of yours with `MONTHLY_REPORTS_CRON` set to a minute from now, then put it back), the frontend's three `REACT_APP_*` settings are the production values.
4. **Choose the day** inside the window; tell the users (a few minutes of unavailability and the day).
5. **Create the production application now, with nothing connected** (so that its build is not part of the outage and no second system acts): `clever create -t docker <name>` with the same organisation, `CC_DOCKERFILE=chef-rs/Dockerfile`, the three `REACT_APP_*` build arguments, **no database add-on linked, every `*_ENABLED` set to `false`, no domain**, then deploy once. It builds and then **stops at start for want of the database variables** ("missing POSTGRESQL_ADDON_HOST"): that is expected and is what keeps it from acting. Write down the build time. The add-on is linked, and the real job flags set, only at step C7.
6. **Check that the legacy application can be started again**: its last production commit is recorded (below), its build still passes, its environment is untouched.

## B. The environment of the new application

Same names as the legacy (ADR-002), nothing renamed:

| Variable | Value |
|---|---|
| `POSTGRESQL_ADDON_HOST`, `_PORT`, `_DB`, `_USER`, `_PASSWORD` | the **same** add-on, linked to the new application **at step C7** (Clever Cloud sets them) |
| `JWK_PROVIDER`, `JWK_ISSUER`, `JWT_CLIENT_ID` | as the legacy (RS256, RSA 2048: Q-1-14, answered) |
| `MAILPACE_API_KEY`, `MAILPACE_SMTP_SERVER`, `SENDGRID_PORT`, `EMAIL_RECIPIENTS` | as the legacy (`MAILPACE_API_KEY` is **required** at start) |
| `SLACKBOT_ENABLED`, `SLACKBOT_CRON`, `SLACK_USER_TOKEN`, `SLACK_SIGNING_SECRET` | as the legacy |
| `RECURRENT_SCHEDULES_ENABLED`, `_CRON`, `MONTHLY_REPORTS_ENABLED`, `_CRON` | as the legacy (Q-1-05) |
| `PORT` | `8080` (the image's default) |
| `LOGLEVEL` | as the legacy |
| `REACT_APP_BASE_URL`, `REACT_APP_REALMS_URL`, `REACT_APP_CLIENT_ID` | the frontend's build-time values, as the legacy's production build (**build arguments**) |
| `CC_DOCKERFILE` | `chef-rs/Dockerfile` |
| `SLACK_API_BASE_URL` | **not set** (the default is the real Slack; it is the test seam of IMP-1-11) |

Copy the legacy's environment to the new application with the CLI's import (`clever env -a <legacy> | clever env import -a <new>`: check in staging that secrets are copied and the Clever Cloud add-on variables are not duplicated), then **diff the two lists by name** and read the diff (it also covers the optional variables the table does not list: `POSTGRES_MAX_POOL_SIZE`, `KTOR_ENV`, `LOGLEVEL`).

## C. Cut-over day (the order of the day)

`DATABASE_URL` below is the production add-on's connection string, **built by hand from the `POSTGRESQL_ADDON_*` variables** of the legacy application (`postgres://USER:PASSWORD@HOST:PORT/DB`): it is an environment variable of **your shell** for the `psql` and `pg_dump` commands only, never a variable of an application, and it is never pasted into the repository or into a chat.

Times are relative; the person who owns the go-live writes the real ones in `../runbook.md`. Every step has a check; **a failed check stops the sequence** and the next move is the decision of `rollback.md`. The legacy is stopped at step 5, **before** the snapshot and before anything is started: from there no system writes until the new one starts, so the snapshot and the "before" counts are exact.

| # | Step | Check |
|---|---|---|
| 1 | **Go/no-go** (`../runbook.md`): every box ticked; the report mail of the month has been sent (the legacy's `MONTHLY_REPORTS` ran on the 1st at 02:00 and the mailbox has it); it is not Monday or Tuesday morning. | the owner of the green light says go |
| 2 | **Record the legacy's production commit** (`git rev-parse production` / the deployed version) and the new image's commit (`git rev-parse HEAD`, the commit CI passed). | both written in `../runbook.md` |
| 3 | **Announce the freeze** to the users. | they have been told |
| 4 | **Stop the legacy application** (`clever stop -a <legacy>`): no more writes, no more jobs. | the legacy URL is down; `clever status -a <legacy>` says stopped |
| 5 | **Snapshot of the database** (ADR-004), with the add-on's backup, **now that nothing writes**. | the backup is listed and has a size; its restore was timed in staging |
| 6 | `psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f .modernisation/smoke/db-sanity.sql` on production, **read-only**; save the output: this is "before". | schema version 12, no invariant row |
| 7 | **Start the new application**: link the production database add-on (`clever service link-addon <addon> -a <new>`), set the real job flags of Q-1-05, then `clever restart -a <new>` (the image was built in step A6 and in staging; **whether a restart rebuilds the image is to be confirmed in staging: if it does, the build time is part of the outage**; to deploy a given commit use `clever deploy -a <new> --ref <commit>`: confirm the option). | logs: `Schema at V12`, `The chef app is ready to roll`; no error |
| 8 | **Move the domain**: remove the production domain from the legacy application and add it to the new one (`clever domain rm <fqdn> -a <legacy>`, `clever domain add <fqdn> -a <new>`; same Clever Cloud infrastructure, so no DNS change is expected: **confirm in staging**). The Keycloak redirect URIs are unchanged (same URL). | `curl -s -o /dev/null -w '%{http_code}' https://<fqdn>/health-check` is 200 and the logs of the new application show the request |
| 9 | **Smoke**: `BASE_URL=https://<fqdn> ADMIN_TOKEN=… NORMAL_TOKEN=… .modernisation/smoke/smoke.sh` (read-only). Then **by hand**: sign in as an admin and as a normal user, list the lunches, answer a lunch and change it back, download the report of last month and open it in a spreadsheet. | the script reports 0 failed and 0 skipped; the report opens |
| 10 | `smoke/db-sanity.sql` again: "after". Compare with "before": no table has fewer rows; the invariant queries return nothing. | the two outputs agree (rows may have grown by what step 9 wrote) |
| 11 | **Jobs**: confirm in the logs of the new application that the jobs are scheduled exactly as the legacy's were (Q-1-05), and that **the legacy's jobs cannot run** (it is stopped; its application is not scaled up). | the flags in the environment equal the legacy's; nothing else |
| 12 | **Watch** for an hour: the logs of the new application (errors, 5xx), the first real users. | no unexplained error |
| 13 | **Decide**: stay, or roll back (`rollback.md`). Say it aloud and write the time. | the owner of the green light |

## D. After

- **Do not delete the legacy application** for the weeks it takes to be sure. **Do not scale it up** (two systems would act on the database).
- **The next monthly report** (the 1st at 02:00) and **the next Monday and Tuesday reminders** (10:00) are the first runs of the jobs on the new system if they are enabled: check the mailbox and the Slack messages the morning after.
- **No schema change**, from either system, until the legacy is retired (`rollback.md`: the point of no return).
- Known defects D-1-01 to D-1-21 are **kept** (ADR-001); do not "fix" them during the first days.

## E. What was and was not tested

- Tested (run by the preparers on the lead's machine on 2026-12-17; **the outputs were not kept in the repository**): the service against the golden scenario (202 steps, kept by CI), the smoke script's anonymous half against a local service and a fresh database (7 passed), `db-sanity.sql` on a fresh schema (its text compared with V1 to V12, then run). **The image** was built from a clean `git archive` of this branch (`docker build -f chef-rs/Dockerfile -`; no `buildx`, the legacy builder): it builds, is **128 MB**, runs as the non-root user (uid 10001), starts against a database at V12 (`Schema at V12`, `The chef app is ready to roll`) and serves the application page; the smoke script's anonymous half passes against the **container** (7 passed, 2 skipped for want of tokens). The same image was not built on Clever Cloud.
- **Not tested, to do in staging** (the whole of section A6 and C7, the Clever Cloud commands, whether a restart rebuilds, the add-on link):** the Docker image on Clever Cloud; the Clever Cloud commands above; the authenticated half of `smoke.sh` (it needs tokens; its expectations come from the golden data); the mail relay over TLS; Slack over the real API; the domain move.
