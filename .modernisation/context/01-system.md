# Context pack, layer 1: what the system does

Read this first. It points to the details; it does not copy them.

## In one paragraph

Lunatech Chef is the lunch planner of the Lunatech offices. An admin plans lunches (a menu of dishes, in an office, on a date, once or every 7 to 28 days).
Every employee is signed up "no answer yet" for every lunch and says yes or no in the web app or from a Slack reminder. Office staff see who is joining each
lunch and add the number of external guests. Each month, finance receives an Excel report of who attended.

## Users and stakeholders

| Who                                                             | What they do                                                                              | Where                      |
| --------------------------------------------------------------- | ----------------------------------------------------------------------------------------- | -------------------------- |
| Employee (any Lunatech Keycloak user)                           | Logs in, answers lunches, sets preferred office, opts out                                 | S-04, S-05, S-06, Slack DM |
| Admin (Keycloak client role `admin`, groups backoffice and hrm) | Manages offices, dishes, menus, schedules, employees; sets guest counts; downloads report | S-07..S-21                 |
| Finance (NL only; confirmed by Leonor 2026-11-27, Q-2)          | Receives the monthly report email                                                         | E-01                       |
| Operations                                                      | Clever Cloud env vars, Keycloak, Slack app, SMTP                                          | Q-5, Q-6                   |
| App owner and tech lead                                         | Tanguy Serrand                                                                            |                            |

## Glossary

| Term                | Meaning                                                                                   |
| ------------------- | ----------------------------------------------------------------------------------------- |
| Schedule            | One planned lunch: menu + office + date. Called "lunch" in the UI                         |
| Recurrent schedule  | A rule: menu + office + every N days + next date; turned into schedules by the Monday job |
| Attendance          | One user's answer for one schedule: yes, no, or no answer yet (NULL)                      |
| External attendance | Number of guests (non-employees) for one schedule                                         |
| Opt out             | User asks never to be reminded (only affects Slack reminders)                             |
| Inactive            | User not found in Slack; set by the reminder job only                                     |
| Soft delete         | `is_deleted = true`; nothing is physically removed except dish-menu links                 |

## Census

See the top of [`inventory.md`](../inventory.md): about 8.7k lines (Kotlin 3.9k, React 4.5k), 9 tables, 47 endpoints, 3 jobs, 4 integrations.

## Where to find what

| Topic                                                     | File                                                                                                                                                   |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Scope: every screen, API, job, file, integration, message | [`inventory.md`](../inventory.md)                                                                                                                      |
| Modules (candidate migration units M-01..M-12)            | [`modules/`](../modules/)                                                                                                                              |
| Business rules R-001..R-074                               | [`rules.md`](../rules.md)                                                                                                                              |
| Data dictionary                                           | M-scans summarised in the modules; source of truth `src/main/resources/db/migration/V1..V12` and `src/main/com/lunatech/chef/api/persistence/schemas/` |
| Golden datasets and gaps                                  | [`golden/README.md`](../golden/README.md)                                                                                                              |
| What tests compare                                        | [`parity.md`](../parity.md)                                                                                                                            |
| Bugs kept on purpose                                      | [`known-defects.md`](../known-defects.md)                                                                                                              |
| Later improvements (not in scope)                         | [`improvement-backlog.md`](../improvement-backlog.md)                                                                                                  |
| Risks                                                     | [`risks.md`](../risks.md)                                                                                                                              |
| Open questions                                            | [`STATE.md`](../STATE.md)                                                                                                                              |

## Things that surprise newcomers

- Dates travel as `[2026, 11, 26]` arrays, not ISO strings.
- "No answer" and "no" look the same in the web app but not to the Slack reminder.
- Every user is signed up for every lunch in every office.
- The monthly report download is Base64 text, decoded by the SPA.
- All three jobs are off unless enabled by env vars; in production all three run (confirmed).

---

**Review:** reviewed by Tanguy Serrand (tech lead and app owner; architect and AI engineer hats) on 2026-12-01, no corrections. Client expert review: not done; gap accepted in writing by Tanguy Serrand on 2026-12-03 (gates/gate-1.md, second session).
