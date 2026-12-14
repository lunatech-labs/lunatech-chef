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
