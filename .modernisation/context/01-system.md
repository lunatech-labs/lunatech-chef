# Context pack, layer 1: what the system does

Lunatech Chef, legacy at baseline `aa5c15a`. Written in step 1 (2026-12-14). Short on purpose: it points to the detail, it does not copy it. Reviewed and approved by Matheo Brise (business expert and decider) on 2026-12-14, and corrected the same day after the gate 1 agent check (stale seats, parity status, register ranges). A second team member has not reviewed it (solo run).

## In one paragraph

Lunatech Chef plans the shared office lunches at Lunatech. Admins keep a catalogue of offices, dishes and menus, and plan lunches (a menu at an office on a date), once or on a repeating rhythm. Everyone is enrolled in every planned lunch as "not answered", and says yes or no on the website or with a button in a Slack reminder. Everyone can see who is joining. Admins record external guests. On the first of each month, finance gets an Excel workbook of who ate where, which admins can also download for any month.

## Users and stakeholders

| Who | What they do | Where in the system |
|---|---|---|
| Employee (any Keycloak user with a verified email) | Says yes or no to lunches, sees who joins, picks an office, opts out | S-03, S-04, S-05; Slack DMs |
| Admin (Keycloak client role `admin`, held by the `backoffice` and `hrm` groups per CLAUDE.md) | Manages offices, dishes, menus, lunches, users; sets guest counts; downloads reports | S-06..S-11 |
| Finance (`finance@lunatech.nl` by default) | Receives the monthly report and relies on its exact layout | E-01 |
| Operations | Runs it on Clever Cloud (a single instance; JVM Europe/Amsterdam, en_NL), Keycloak, Slack app, SMTP | M-1-06 |
| Client seats (decider, business expert, operations) | All three held by Matheo Brise, also the Lunatech lead (Q-1-01, RK-1-08) | `TEAM.md` |

## Glossary

| Term | Meaning | In code |
|---|---|---|
| Lunch / schedule | A menu served at an office on a date | `schedules`, `Schedule` |
| Recurrent schedule | A rule that creates a lunch every N days (7, 14, 21, 28) | `recurrent_schedules` |
| Attendance | One user's answer for one lunch: not answered (null), yes, no | `attendances.is_attending` |
| External attendance / guests | Number of people from outside joining a lunch | `external_attendances.attendances_count` |
| Opt out | The user wants no lunches and no reminders | `users.opt_out_lunches` |
| Inactive | The user has no active Slack account; set by the reminder job | `users.is_inactive` |
| Deleted | Hidden everywhere, never erased (soft delete) | `is_deleted` on every table |
| Provisioning | Creating the user at first `GET /me` | `UsersService.provision` |
| LunchBot | The Slack reminder sender | `slackbot/` |

## Census

Backend 4,560 lines of Kotlin (80 files), frontend 4,929 lines of JS/JSX (51 files), 12 SQL migrations, 9 tables, 47 endpoints, 3 Quartz jobs, 3 external systems (Keycloak, Slack, SMTP). Detail: [`inventory.md`](../inventory.md#census-2026-12-14-baseline-aa5c15a).

## Where to read more

| What | Where |
|---|---|
| Scope, item by item | [`inventory.md`](../inventory.md) |
| Modules (candidate units) | [`modules/`](../modules/): M-1-01 attendance, M-1-02 planning (oversized, split proposed), M-1-03 users and auth, M-1-04 reports, M-1-05 Slack, M-1-06 platform |
| Business rules | [`rules.md`](../rules.md), lane 1, R-1-01..R-1-26 |
| Data dictionary | migrations `src/main/resources/db/migration/V1..V12`, summarised per module; schema golden is a gap ([`golden/B-04`](../golden/B-04/README.md)) |
| Golden datasets | [`golden/README.md`](../golden/README.md): 121 steps, 20 interfaces captured; gaps are screens, the SPA, outbound Slack and the schema |
| What must be the same | [`parity.md`](../parity.md) (signed by the decider, 2026-12-14) |
| Bugs kept on purpose | [`known-defects.md`](../known-defects.md), D-1-01..D-1-21 |
| Open questions | [`questions.md`](../questions.md), Q-1-01..Q-1-13 (open: Q-1-02, Q-1-11; partly open: Q-1-05) |
| Risks | [`risks.md`](../risks.md), RK-1-01..RK-1-09 |
| Later, not now | [`improvement-backlog.md`](../improvement-backlog.md) |

## Things that surprise newcomers

- Nothing is ever erased, and "not answered" is shown as "not joining" (R-1-02, R-1-15).
- Every user is enrolled in every lunch of every office (R-1-01, R-1-17). Offices only filter the views.
- Deleting things has side effects that look like bugs, and are kept: recurring rules outlive their office or menu (D-1-19), and a deleted user disappears from past reports (D-1-21).
- The `/reports` download is base64 text (D-1-05). The frontend decodes it.
- Production behaviour depends on settings that are not in the repository: job flags, time zone, locale, recipients (RK-1-04).
- CLAUDE.md is out of date: the frontend is React 19 with Vite, and the Ktor plugin is 3.6.2 (IMP-1-07).
