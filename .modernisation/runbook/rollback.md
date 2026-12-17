# Rollback runbook (ADR-004)

**Status: written, not rehearsed.** The timings below are **to be measured in staging and written in by the person who rehearses**; none is known yet. The Clever Cloud commands are the `clever` CLI's names from memory: check them in staging first. Owner: Matheo Brise, the agents' review. Never run against production without the decision of section 1.

- **The option (ADR-004):** *keep the legacy warm through the shared database, plus a snapshot.* The legacy application stays on Clever Cloud, **stopped, not deleted**, with its environment untouched; the database is the same. Rolling back is **moving the domain back and starting the legacy**: no restore, no data loss, no sync to build. The **snapshot** taken just before the cut-over is for one case only: data found **corrupted**.
- **Why it works:** the Rust service writes only in the legacy's own shapes, proven against the golden data and the shared schema V12 (`../data-migration.md`); neither system may change the schema before the point of no return.

## 1. Who decides, and until when

- **Who:** Matheo Brise, owner of the green light (ADR-004). Nobody else rolls back; if he cannot be reached the system stays as it is.
- **Roll back if** (any one, seen after step 6 of `switch.md`): the smoke script fails or cannot run; people cannot sign in (a 401 for everyone: the first thing to check is the token's key and issuer); the lunches or answers shown are wrong against what the legacy showed; the report or the mail is wrong; a sustained rate of 5xx; the service restarts in a loop.
- **Until when: the point of no return is the first schema change after go-live** (ADR-004), by either system. Until then, rolling back is always possible and costs minutes. After it, the way is forward only. **Therefore: no migration, no `ALTER`, no new Flyway version until the legacy application is retired**, and the legacy application is kept until the owner of the green light says so in writing (recommended: at least until after one monthly report and two Monday-Tuesday reminder runs on the new system).

## 2. Rollback to the legacy (the normal case): numbered steps

Copy and run them in this order. After each, read the check; if it fails, stop and decide (section 4).

1. **Say it and write the time.** "Rollback decided at HH:MM, reason: …" in the log of the go-live.
2. **Stop the Rust application** so that it acts on nothing: `clever stop -a <new application>`. *Check:* the application is stopped (`clever status -a <new application>`), its URL answers nothing.
3. **Move the domain back**: `clever domain rm <fqdn> -a <new application>` then `clever domain add <fqdn> -a <legacy application>`. *Check:* `curl -s -o /dev/null -w '%{http_code}' https://<fqdn>/health-check` answers (the legacy, once started, answers 200; until then a gateway error is normal).
4. **Start the legacy application**: `clever restart -a <legacy application>` (it starts a stopped application) and wait for it to be up. *Check:* the logs show the application is ready (the legacy logs "The chef app is ready to roll"), no migration error (its Flyway finds V12 and nothing to do).
5. **Check the service**: sign in as an admin and as a normal user, list the lunches, answer one and change it back, download the report. The read-only part of `smoke/smoke.sh` runs against the legacy too (same routes, same statuses: it was written from the golden data of the legacy), **except** nothing that is new in the Rust service: nothing is.
6. **Check the data**: `psql "$DATABASE_URL" -f .modernisation/smoke/db-sanity.sql` ("after rollback"); compare with "before" and "after the switch" of `switch.md`: no table has fewer rows, the invariant queries return nothing.
7. **Jobs**: the legacy's jobs run again with **its** environment (Q-1-05, untouched). Do not enable anything. The Rust application must **stay stopped** (two systems must never both run).
8. **Tell the users** the service is back and that anything they did while the new version ran is kept (it is in the same database).
9. **Keep the evidence**: the logs of the Rust application (`clever logs -a <new application> --before … --after …`, saved), the output of the smoke script, the time of each step. The analysis happens afterwards, never during the incident.

**Duration:** to measure in staging (stop, domain, start of the legacy, checks): ______ minutes. **Written by:** ________ **Date of the rehearsal:** ________ (not filled by the preparers).

## 3. Rollback with the snapshot (data found corrupted): only then

Use it **only** when `db-sanity.sql` or a user shows lost or corrupted data that the rollback to the legacy did not fix. It **loses every write since the snapshot** (answers and lunches made on the new system and, if the legacy ran in between, on the legacy).

1. Do section 2, steps 1 to 4, but **do not let users in**: keep the maintenance state (the stopped applications).
2. **Save what would be lost**: `pg_dump "$DATABASE_URL" --data-only -t attendances -t external_attendances -t schedules -t recurrent_schedules -Fc -f after-cutover-<date>.dump` (kept outside the repository: it holds personal data).
3. **Restore the snapshot** with the add-on's restore (or `pg_restore --clean --if-exists -d "$DATABASE_URL" <snapshot dump>` if the snapshot is a dump): the command and its **duration are measured in staging**: ______ minutes.
4. Start the legacy, run section 2's checks 5 and 6.
5. Decide with the business which of the saved writes are replayed by hand. Never replay them by script without reading them.

## 4. If a step fails

- **The legacy does not start**: its logs name the cause (the usual one is the add-on or an environment variable). The environment was not touched by the switch; the fix is in the application, not the data. As a last resort rebuild it from the recorded production commit (`switch.md` step 2: `git checkout <commit>` and `clever deploy`), which takes the full Gradle and npm build, several minutes.
- **The domain does not move back**: the domain is the one thing that cannot be rehearsed without a staging domain; do it in staging first. The fallback is the application's own `*.cleverapps.io` address for the legacy while the domain is fixed.
- **Both applications are running by mistake**: stop the Rust one first, then check `db-sanity.sql` and the jobs' last runs (a double monthly mail or double reminders are the visible damage).
- **After the point of no return** (a schema change was made): there is no rollback to the legacy. Fix forward on the Rust service, from a branch, with the CI.

## 5. What was and was not tested

Tested: that the legacy reads what the Rust service writes, as far as the golden scenario goes (202 steps through the shared schema); the shared-database design. **Not tested: any step above on Clever Cloud**, the duration of any of them, the snapshot and its restore, the domain move, the legacy's restart after weeks stopped.
