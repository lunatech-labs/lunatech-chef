# Modernisation state

- **Project:** lunatech-chef
- **Legacy code path:** `.` (whole repository)
- **Legacy stack:** Kotlin, Ktor/Gradle, PostgreSQL, Keycloak, React + Vite, Clever Cloud, Slack bot
- **Can the legacy run locally:** yes (`gradle devRun`: Postgres + Keycloak in Docker)
- **Baseline commit:** `aa5c15a4ce0e2c5269b303fa272d57405d1d04cd` (`origin/master` and `production`, merged into `modernisation-trial` as `bd7eb2a` on 2026-12-08). Previous baseline: `098abd874ea3fe01eb3c20fd6625288f2f62bb29` (2026-11-26 to 2026-12-08). See "Legacy changes during the migration".
- **Working tree clean at baseline:** no. Only setup changes were present: `.gitignore` no longer ignores `/.claude` (plus a trailing newline), and `.claude/` (the modernise skills) was untracked. No legacy source file was modified.
- **New code location:** `rust/` (Cargo workspace at the repository root; in `allowPaths` of `.modernisation/guard.json` since 2026-12-03, ADR-002)
- **Target stack:** Rust (axum, sqlx with PostgreSQL, tokio), same shape, same database and schema (frozen at V12), React SPA unchanged (ADR-002); switch by double run (ADR-003); rollback by keeping the legacy warm, go/no-go owner Tanguy Serrand (ADR-004)
- **Started:** 2026-11-26

| Step | Status | Gate signed by | Date |
|---|---|---|---|
| 1. Understand | gate signed | Tanguy Serrand (tech lead and app owner, for both sides) | 2026-12-03 |
| 2. Decide | gate signed | Tanguy Serrand (tech lead and app owner, for both sides) | 2026-12-04 |
| 3. Build and prove | not started | | |
| 4. Switch | not started | | |

Status values: `not started`, `in progress`, `waiting for gate`, `gate signed`, `stopped`.

## Legacy changes during the migration

The legacy keeps evolving in production while it is migrated. Rule (Tanguy Serrand, 2026-12-08): every legacy change on `master` is merged into `modernisation-trial`, the baseline moves to it, the golden data are recaptured, and the units it affects are re-checked or re-briefed. Rules, modules and known defects are updated from the code, and the change is listed here.

| Date | Legacy commit | Change | Effect |
|---|---|---|---|
| 2026-12-08 | `aa5c15a` (merge of `62686cc`, PR #980, Leonor) | Monthly report: one block per office **and day** instead of per office per week | R-070, R-072, D-08, M-10 updated; golden A-47, B-02 recaptured; new golden case `rotterdam-prev-a2` (two lunches, same office, same day); U-09 |
| 2026-12-08 | same merge: `6506bd5`, `59be6e1`, `24d9632`, `5cc700e`, `3d2002e` (dependabot), `8f73015` (CI), `f0579b8` (docs) | Ktor 3.6.2, Jackson 2.23.0, Flyway 13.13.0, PostgreSQL driver 42.7.15, logback, simple-java-mail, Gradle 9.9.3; npm bumps; frontend tests in CI; README | Full recapture to catch changed framework texts. The README now says the recurring job runs every day; the code still runs it on Mondays (`application.conf:63`): the README is wrong |

## Open questions

| # | Question | For whom | Raised in step | Answered |
|---|---|---|---|---|
| Q-1 | Are these dead / out of scope: S-23 `/loginUser`, A-01 `GET /` duplicate, A-06, A-08, A-11, A-15 (GET-by-id without frontend caller), A-14 POST `/users`, A-18 POST `/attendances`? Check access logs for callers. | App owner + operations (access logs) | 1 || Keep all of them as in the legacy (in scope); note as a possible later enhancement (IB-18). (Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand) |
| Q-2 | Who consumes the monthly report (F-01, E-01, A-47) and what must it show: week numbering (locale-dependent today), external guests per city per week (today: one day's value, not a sum), real recipients (`EMAIL_RECIPIENTS`)? | Finance / report owner | 1 || Finance receives the monthly report; only used in NL. Keep the legacy report as is (D-08, D-09, D-10 kept); review later (IB-19). Real recipients not given: still unknown, falls under Q-6. (Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand) |
| Q-3 | Slack: is the old external bot (lunatech-slackbots) off? Is the Tuesday re-reminder wanted? Is marking users absent from Slack as inactive wanted? | App owner + Slack workspace admin | 1 || The old external bot is off. The Tuesday re-reminder is wanted for people who did not reply on Monday (matches R-060). Marking users absent from Slack as inactive: keep as legacy, review later (IB-20). (Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand) |
| Q-4 | Workarounds: do users answer via the web URL when they miss Slack? Does an admin restart the app to resend reminders (code says a restart sends nothing, SBSchedulerTrigger.kt:24-29)? | App owner + office managers | 1 || Users answer through the web URL or by clicking the Slack message. No restart workaround mentioned. (Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand) |
| Q-5 | Who calls `GET /health-check` (A-02)? | Operations | 1 || Caller not given. Keep as legacy; a real health check is a nice-to-have (IB-21, D-24). (Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand) |
| Q-7 | Provide a **test** Slack workspace with a bot token and signing secret (never the Lunatech workspace) to capture B-03/E-02/I-02 golden data. Note: the legacy base URL is hard-coded to slack.com, so capture goes to Slack's real API for that test workspace. | App owner + Slack admin | 1 || Done 2026-12-01: test workspace `chef-golden-test` created by Tanguy Serrand (bot token kept outside the repo in ~/.config/chef-golden/slack.env); B-03/E-02/I-02 captured. Follow-up agreed with Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| Q-6 | Production runtime facts: cron env overrides, JVM timezone and locale, single instance, contents of `override.conf`. | Operations (Clever Cloud) | 1 || Keep as legacy, review later (IB-22). **The facts themselves were not given**: cron overrides, JVM timezone and locale, instance count, override.conf remain unknown (RK-02 stays open). (Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand) |
| Q-8 | How does the legacy's Flyway 13 (default configuration, `DBEvolution.kt:8`) react to an applied migration it does not know in `flyway_schema_history`? It must be checked before the point of no return rules can rely on it (ADR-004 rule 1) | Tech lead (local test) | 2 | |
| Q-9 | Delivery lead: confirm the effort estimate in `backlog.md` (48-79 person-days, U-00..U-12) | Delivery lead | 2 | |
| Q-10 | Before U-12: replay clock (I-1), replay authentication and Slack signatures (I-2), owners of production request capture, production access and staging (I-3) | Tanguy Serrand, operations | 2 (gate 2) | |
| Q-11 | Leonor (client, built the legacy) has left Lunatech and cannot be reached (Tanguy Serrand, 2026-12-15). Who answers business questions about the legacy from now on (an office manager, finance for the report)? | Tanguy Serrand | 3 | |

## Log

- 2026-11-26 workspace initialised
- 2026-11-26 step 1 started
- 2026-11-26 inventory drafted from 5 parallel scans (~25 citations spot-checked); round 1-2 confirmation with Tanguy Serrand (tech lead and app owner): B-01..B-03 confirmed running in production, critical interfaces chosen, Q-1..Q-6 opened
- 2026-11-26 golden capture run twice (fixed Slack payload encoding in the script); 131 HTTP cases, 9 DB snapshots, B-01 and B-02 captured; 5 defects reproduced. Parity choices made by Tanguy Serrand; Slack gap not accepted, visual screen comparison requested
- 2026-11-26 parity table left unsigned on purpose: Tanguy Serrand signs after the screen capture and the Slack test-workspace capture. Step 1 stays in progress (gate 1 exit criteria not met: inventory mostly unconfirmed, rules not reviewed by the business, parity unsigned, 2 dataset gaps)
- 2026-11-27 screen capture script written (golden/capture/run_screens.sh, Playwright); API and screen captures re-run together on 2026-11-27: 131 HTTP cases, 36 screen cases, 0 failures. Golden coverage 77/81; remaining gaps S-02 (transient), B-03/E-02/I-02 (Q-7)
- 2026-12-01 answers to Q-1..Q-7 imported from the walkthrough sheet (artifact "Chef questions for Leonor", meeting 2026-11-27, Leonor and Tanguy Serrand): Q-1..Q-6 answered (mostly "keep as legacy, review later", logged as IB-18..IB-22), Q-6 facts still missing, Q-7 follow-up owned by Tanguy Serrand with Claude
- 2026-12-01 Slack capture (golden/capture/run_slack.sh) against the test workspace `chef-golden-test`; all three captures re-run on 2026-12-01 (131 HTTP cases, 36 screens, 3 Slack runs). Golden coverage 80/81 (S-02 transient). First attempt lost to Slack rate limiting: logged as D-28. D-29 found (returning Slack member gets no reminder in the run that reactivates them)
- 2026-12-01 Tanguy Serrand confirmed receiving the 3 reminder DMs from chef-golden-bot in the test workspace at 10:22 (run 2), matching golden/B-03/expected/run2-member-active.json
- 2026-12-01 parity decision changed by Tanguy Serrand: screens must keep the same functionality, the look may be modernised (no visual comparison, screenshots reference only). Open point: are user-facing texts free to change?
- 2026-12-01 Tanguy Serrand: user-facing texts on screens stay exactly as in the legacy (compared literally); only the look may change
- 2026-12-01 parity table signed by Tanguy Serrand (tech lead and app owner), as written: screens compared on functionality and exact texts (one block per page, order included), not looks; Slack outbound captured on the test workspace
- 2026-12-01 inventory and rules re-checked against Q-1..Q-7: confirmed S-04, A-12, A-19, I-02, I-03, I-04 and rules R-062, R-063, R-070, R-071, R-072 from the answers of 2026-11-27 (Leonor). Not covered by any answer: 57 inventory items (37 rows), 27 rules
- 2026-12-01 questionnaire answered by Tanguy Serrand (tech lead and app owner): all 57 remaining inventory items confirmed in use (keep as legacy); all 27 remaining rules confirmed, 7 of them to review after go-live (IB-23..IB-28; D-01, D-04, D-05, D-06 kept). Inventory 81/81 confirmed, rules 34/34 reviewed. Step 1 set to waiting for gate
- 2026-12-01 gate 1 held: 2 criteria failed (golden gaps not accepted in writing, context pack not reviewed), 12 important findings from the independent review. Decision by Tanguy Serrand: **adjust**. Step 1 back to in progress; actions in gates/gate-1.md
- 2026-12-01 gate 1 adjust answers (Tanguy Serrand): Leonor's role recorded (client, built the legacy); answer records in records/; parity changed (headers, en_NL week numbers, Slack and weekday masks), to be signed again; golden gaps accepted in writing; RK-03/RK-04 accepted; context pack reviewer: Tanguy Serrand
- 2026-12-01 context pack layer 1 reviewed by Tanguy Serrand, no corrections (client expert review not done)
- 2026-12-01 gate 1 adjust fixes done and all captures re-run: bold cells, headers (all but volatile), snapshots by business keys, weekday masks as D±n, S-19 inactive user case, Slack id not kept, email masked in local logs; 0 screen failures, 3 Slack runs as expected. parity.md waits for re-signature
- 2026-12-01 parity table signed again by Tanguy Serrand (tech lead and app owner) after the gate 1 changes
- 2026-12-03 gate 1 held again: 6/7 criteria pass; criterion 7 (client expert review) accepted as a gap by Tanguy Serrand. Decision by Tanguy Serrand: **adjust** (mask the Server header, fix N-2..N-8, recapture, sign parity again). Step 1 stays in progress; actions in gates/gate-1.md
- 2026-12-03 gate 1 fixes applied (Server header masked, A-47 empty-month headers, en_NL pinned, sort ties, local path masked, RK-04 text, stale texts, R-050 citation) and all captures re-run: screens 0 failures, B-03 0/3/0 messages, no email leak. Parity table changed, waiting for a new signature; D-29 gap proposed (replaced by the run 4 capture, see next line)
- 2026-12-03 D-29 (returning user alone never reactivated) captured as B-03 run 4 on the test workspace instead of being left as a gap, at Tanguy Serrand's request: 0 messages, member still inactive. Base capture re-run first (no email leak)
- 2026-12-03 parity table signed a third time by Tanguy Serrand (tech lead and app owner) after masking the Server header
- 2026-12-03 gate 1 held a third time: 7/7 criteria pass (criterion 7 by accepted gap). Decision by Tanguy Serrand (tech lead and app owner): **continue**, gate 1 signed. F-1 (.pyc with a local path, committed by Claude) handled by rewriting the branch history, as decided by Tanguy Serrand
- 2026-12-03 step 2 started
- 2026-12-03 step 2 decisions taken by Tanguy Serrand (tech lead and app owner): keep all 29 known defects, parity unchanged with literal error texts (ADR-001); Rust axum + sqlx + tokio, same shape, same database, SPA kept, code in rust/ (ADR-002); double run with nightly DB copy and replay, legacy acts, Rust stubbed (ADR-003); keep legacy warm, point of no return 4 weeks with 2 month ends, go/no-go owner Tanguy Serrand (ADR-004). Backlog U-00..U-12, pilot U-01
- 2026-12-03 step 2 review of the draft design by modernise-target-architect and modernise-target-stack (review mode). Decisions by Tanguy Serrand: A-23 body compared as valid JSON only (parity.md changed, to be signed again; IB-29); table-ownership map with executor-passing services; mixed-replay parity harness; probe cases in U-00; env-var config; test-only fixed clock; emails logged at debug only; keep-legacy-warm rules (frozen schema on both sides, rollback order, same domain, point of no return decided by Tanguy Serrand with Benoit or Nicolas). Agent profiles revised, waiting for the tech lead's confirmation
- 2026-12-04 target agent profiles confirmed by Tanguy Serrand (tech lead), recorded as of 2026-12-03 as requested, with the three requested additions (jobs and integrations dependency rules, no clock calls outside clock.rs checked by grep, Q-6 items provisional). parity.md signed a fourth time by Tanguy Serrand after the A-23 change
- 2026-12-04 step 2 set to waiting for gate: 4 ADRs accepted (Tanguy Serrand), both target agents specialised and confirmed, backlog U-00..U-12 with pilot U-01, context layer 2 written, spec uplift: not worth it (ADR-002), go/no-go owner Tanguy Serrand (ADR-004). Open: Q-6, Q-8, Q-9
- 2026-12-04 gate 2 held: 6/6 criteria pass, 6 important findings. Decision by Tanguy Serrand (tech lead and app owner): **continue**, gate 2 signed. Point of no return reworded (later of 4 weeks and one B-02 run), sponsor names removed from ADR-004, RK-10..RK-14 added, I-5 accepted. Conditions before U-12 in Q-10
- 2026-12-08 Leonor's report change (62686cc) and 7 other legacy commits merged from master (bd7eb2a); baseline moved to aa5c15a; legacy-change rule recorded; golden case for two lunches at the same office on the same day added; full recapture started
- 2026-12-15 Tanguy Serrand: Leonor no longer works at Lunatech and cannot be reached. Her recorded answers (walkthrough 2026-11-27, report change 2026-12-08) stay valid as written; the drafted reply to her was not sent. RK-04 and RK-09 updated; Q-11 opened (replacement business contact)
