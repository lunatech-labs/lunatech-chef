# Improvement backlog (for later, not in this migration)

Everything noticed that is worth doing after go-live, so scope stays honest and nothing is lost. Fed all through the project, handed over with the handover pack. Bugs kept on purpose live in `known-defects.md`; they are the first items of this backlog and are not copied here.

One section per lane. Write only in your own section. IDs carry the lane number: `IMP-2-04`.

Type values: `improvement` (new or better behaviour), `debt` (code, tests, structure), `performance`, `security`, `operations`, `data quality`, `client request` (asked during the project, sent here by whoever heard it).

Source: who raised it (module, user, reviewer finding, gate review). Priority is a suggestion: the client's decider and the lead order this list at handover.

Rules: nothing here is built during the migration. An item moves out only through a signed scope decision.

## Lane 1

| ID | Item | Type | Why it matters | Source | Found in (step or unit) | Suggested priority |
|---|---|---|---|---|---|---|
| IMP-1-01 | Remove N+1 queries in the "with info" services and menu listing | performance | One query per row for every list screen | `persistence/services/*WithScheduleInfoService.kt`, `SchedulesWithMenuInfoService.kt`, `MenusService.kt:31-48` | step 1 | medium |
| IMP-1-02 | Add unique keys: attendances (schedule, user), dishes_on_menus (menu, dish); consider case-insensitive user email | data quality | Duplicates are possible today | `mig/V4`, `mig/V8`, `mig/V11` | step 1 | medium |
| IMP-1-03 | Replace the unbounded in-process user cache, or make it safe for more than one instance | operations | Stale users across instances; rolled-back user can stay cached | `persistence/services/UsersService.kt:34-35,147-148` | step 1 | low |
| IMP-1-04 | One explicit time zone for all dates (jobs, deletes, enrolment, frontend) | improvement | Today the jobs, server and browser can disagree on "today" | D-1-03, D-1-08, D-1-09 | step 1 | high |
| IMP-1-05 | Quartz: shut down on stop; persistent job store or misfire policy; single-instance guarantee | operations | Missed runs are lost; duplicate runs with two instances | `Application.kt:217-220`, `quartz.properties:7` | step 1 | medium |
| IMP-1-06 | Clean up config names (`SENDGRID_PORT`, `SLACK_USER_TOKEN`) and make `MailerConfig` optional when reports are off | operations | Leftover names from a provider change | `application.conf:39-58`, `Application.kt:105` | step 1 | low |
| IMP-1-07 | Update CLAUDE.md: React 19 + Vite (not React 18 / CRA), Ktor plugin 3.6.2 | debt | Docs drift misleads newcomers and agents | `frontend/package.json:22-57`, `build.gradle.kts` | step 1 | low |
| IMP-1-08 | Delete confirmations in admin lists; show attendance and report errors to the user | improvement | Deletes are immediate; failures only logged to console | `frontend/src/components/admin/*/List*.jsx`, `ReportsActionCreators.js:37-39` | step 1 | low |
| IMP-1-09 | Define page components outside `Main` to avoid remounting routes on every Redux change | debt | Typed input can be lost on background refresh | `frontend/src/components/Main.jsx:196-400` | step 1 | low |
| IMP-1-10 | Remove dead code: `UUIDSerializer` (kotlinx, not referenced anywhere in `src/main`), `WhoIsJoining` `handleSave`/`externalCount` button | debt | Noise | `api/serialization/UUIDSerializer.kt:10`, `frontend/src/components/WhoIsJoining.jsx:177-180` | step 1 | low |
| IMP-1-11 | Configurable Slack API base URL | operations | Without it, outbound Slack cannot be tested against a fake. The decider made it a requirement of the new system when accepting the Slack golden gap (Q-1-13). This is a test seam, not a behaviour change | `SlackApiClient.kt:55`, parity "Slack messages" row | step 1 | high (needed in step 3) |
| IMP-1-12 | The text of a database failure is the driver's: the new service answers sqlx's message, the legacy pgjdbc's (status and type are the same). The golden masks it (`error-text`) and no golden step reaches it. Revisit if a client ever parses these texts | data quality | A difference outside the golden, listed in the reports of U-01 to U-06 (the briefs U-01 to U-04 label it D-1-14, which is the guest-count defect) | unit reports, gate 3 | step 3 | low |
| IMP-1-13 | The lunch + menu + office lookup of the attendance view and of the guest-count view (U-06) is written twice: one store function | debt | Noise, two places to change | `store/attendances_with_schedule_info.rs`, `store/external_attendances_with_schedule_info.rs` | U-06 (stack review) | low |
| IMP-1-14 | The parse of `fromdate` and `office` is repeated in four view handlers: one shared helper | debt | Four copies of one rule | `http/attendances_with_schedule_info.rs` and three more | U-06 (architect review) | low |
| IMP-1-15 | `INSERT INTO attendances` is written three times, once inside U-03's transaction | debt | Three places to change a column | `store/attendances.rs`, `store/users.rs` | U-06 (architect review) | low |
| IMP-1-16 | The three job starts repeat "clone the dependencies, run, log on error": a `spawn_job(name, ...)` helper, a parse-then-spawn split so that `main.rs` validates every cron before spawning any, and a dependencies struct for `start` (monthly report's has seven parameters) | debt | The third copy is the moment to extract | `jobs/recurrent_schedules.rs`, `monthly_report.rs`, `slack_reminders.rs`, `main.rs` | U-08, U-09 (architect reviews) | low |
| IMP-1-17 | `main.rs` (the start, the three job wirings, the abort at shutdown) has no test | debt | A wiring slip is only seen in production | `src/main.rs` | U-05, U-08, U-09 reports | medium |
| IMP-1-18 | A test of the mail's TLS path against a local server with a test certificate authority (the sink and the recording server have no TLS: only "STARTTLS refused" is proven). Until then it is the step 4 smoke test against MailPace | operations | The production relay (587) uses exactly the path nobody has run | `integrations/mail.rs`, `parity/src/doubles/smtp.rs` | U-08 report, gate 3 | high |
| IMP-1-19 | `spawn_blocking` around the workbook writer if reports grow; recipients with non-ASCII characters (`lettre` needs SMTPUTF8) | performance | Not needed for the current data | `http/reports.rs`, `integrations/mail.rs` | U-07, U-08 reports | low |
| IMP-1-20 | Slack: page through `users.list` (D-1-15) and honour the `Content-Type` charset and `_charset_` of the callback if Slack ever sends them | improvement | D-1-15 is kept at go-live; the rest is a difference no real client shows | `integrations/slack.rs`, `http/slack.rs` | U-09 report | low |
