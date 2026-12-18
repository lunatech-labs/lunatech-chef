# Team

Who works on this modernisation, who owns what, and who can say yes. Written by `/modernise init`, kept by the lead. Every skill reads this file first: Claude matches `git config user.email` with the table below to know who is at the keyboard, and never records a decision for someone else.

## People

One line per person, one lane number each. Lane 1 is the lead.

| Lane | Name | Git email | Seat | Hats | Work reviewed by |
|---|---|---|---|---|---|
| 1 | Matheo Brise | matheo.brise@lunatech.nl | lead | tech lead, context, proof, data, DevOps | nobody (solo) |

**Solo run.** One person, so there is no lane to cut and no independent reviewer. Every gate report states that the work had no independent human review.

- **Lead:** owns the shared files, cuts and assigns the work, runs the sessions with the client, prepares the gates. Also owns a lane, the smallest one.
- **Owner:** everyone, the lead included. You own a lane in step 1, units in step 3, a part in step 4.
- **Reviewer:** everyone, for someone else's work. Never for your own.
- **Hats** are optional and can move: *proof* (reviews the parity table, the masks and samples the classified differences: the QA eye), *data* (mapping, migration, reconciliation), *DevOps* (CI, environments, shadow mode, restore). The proof hat is never worn by the lead, because the lead drafts the parity table.
- **Review ring:** each lane is reviewed by the next one, the last by the first. Turn the ring at every gate so that everyone has read everyone's work.
- **Second look by the lead**, after the reviewer and before the merge: units marked high risk in `backlog.md`, each person's first two units, what a junior accepted until the lead says they review alone, and one review in three after that.

## Client

| Seat | Name | Decides |
|---|---|---|
| Decider | Matheo Brise (stated in chat, 2026-12-14; also the lead, see RK-1-08) | The four decisions, the parity table, exceptions to "keep the bugs", continue, adjust or stop at each gate |
| Business expert | Matheo Brise (stated in chat, 2026-12-14; also lead and decider, RK-1-08) | What is live or dead in the inventory, whether a rule is right, which golden cases matter |
| Operations | Matheo Brise (stated in chat, 2026-12-14; also lead and decider, RK-1-08) | Whether the runbook and the rollback work in their reality |

## Who can say yes

| Question | Who answers | Recorded in |
|---|---|---|
| Is this inventory item live, dead or out of scope? | Business expert | `inventory.md` |
| Is this business rule right? | Business expert | `rules.md` |
| What must be the same, what may differ (a mask)? | Decider, prepared by the lead, checked by the proof hat | `parity.md` |
| One of the four decisions, or a bug fixed before go-live | Decider | the ADR, `known-defects.md` |
| Is this lane or this unit proven? | Its reviewer, never its owner | the unit file, or the pull request for a lane |
| May this merge? | One approval from someone who is not the author, and green CI. Shared files: the lead | GitHub |
| Continue, adjust or stop? | Decider | `gates/gate-N.md` |
| A duration or a price | The delivery lead, nobody else | not in this repository |

A question for someone who is not at the keyboard goes to `questions.md`, addressed to them. Nobody answers for them.

## Lanes

What each person owns right now. The lead updates this table at the split of step 1, at the backlog of step 2 and when work is moved.

| Lane | Step 1: legacy paths to read | Step 3: units | Step 4: part |
|---|---|---|---|
| 1 | `.` (whole repository), read as six module groups: M-1-01 attendance and sign-up, M-1-02 planning, M-1-03 users and auth, M-1-04 reports and email, M-1-05 Slack reminders, M-1-06 platform (cut confirmed by Matheo Brise, 2026-12-14) | U-00..U-09 (all units; assignment confirmed by the lead, 2026-12-14; reviewer: agents only, solo) | packaging and deploy, plus every other part (step 4: data n/a, switch, rollback, hardening, go/no-go, handover; confirmed by the lead, 2026-12-17) |

**Shared, owned by the lead:** `build.gradle.kts`, `settings.gradle.kts`, `gradle/`, `clevercloud/`, `docker-compose.yml`, `dockerdev/`, `src/main/resources/` (config and Flyway migrations), `frontend/package.json`, `frontend/vite.config.js`. Solo run: the lead reads them as M-1-06.

## What is yours, what is shared

| Yours: write freely on your branch | Shared: the lead changes it, or approves the change |
|---|---|
| `modules/` for your paths | `STATE.md`, `TEAM.md`, `backlog.md` |
| `golden/<interface>/` for your interfaces | `inventory.md` |
| `briefs/<unit>.md` for your units: brief, report, review | `parity.md` (a new mask is its own pull request, signed by the decider) |
| Your section, "Lane N", of `rules.md`, `known-defects.md`, `questions.md`, `improvement-backlog.md` | `context/` (context pack and decision records), `gates/`, `risks.md`, `runbook.md` |
| New code of your unit | `guard.json`, `.claude/` (skills, agents, guard), build and CI files of the new code |

IDs carry your lane number: `D-2-07` is the seventh defect logged by lane 2. Nobody else can create that ID.

## Working agreement

1. **The base branch moves by pull request only.** Its name is in `STATE.md`. Nobody commits on it.
2. **One branch per piece of work**, cut from a fresh base branch: `understand/lane-2`, `unit/U-07-calendar`, `switch/data`, `shared/mask-dtstamp`.
3. **Push at the end of every day.** Work that is only on one laptop does not exist for the team.
4. **Review before new work.** A review that waits for you comes before your next unit. If anything has waited more than one working day, nobody starts a unit until the queue is empty.
5. **One unit in progress per person.**
6. **The author never accepts their own work.**
7. **You only edit what is yours.** Something wrong in someone else's file is a question for them, not an edit.
8. **Merge the base branch into your branch, never rebase a branch someone else has seen.**
9. **Claude never approves and never merges.** Approving a pull request and merging it are a person's clicks.

## Rhythm

| When | What | Who |
|---|---|---|
| Every day, 15 minutes | The board (`/modernise status`): what waits for review, what is blocked by a question, who starts what | Everyone |
| Every week | Written status with the numbers, decisions needed and blockers; a demo | Lead writes, everyone demos |
| End of each step | Gate review with the evidence | Lead prepares, decider signs |

## Protecting the shared files on GitHub

Done once by a repository administrator, not by Claude: require a pull request, one approval and green CI on the base branch, and require the lead's review for the shared files with a `CODEOWNERS` file such as:

```
/.modernisation/STATE.md      @lead-github-handle
/.modernisation/TEAM.md       @lead-github-handle
/.modernisation/backlog.md    @lead-github-handle
/.modernisation/inventory.md  @lead-github-handle
/.modernisation/parity.md     @lead-github-handle
/.modernisation/risks.md      @lead-github-handle
/.modernisation/runbook.md    @lead-github-handle
/.modernisation/guard.json    @lead-github-handle
/.modernisation/context/      @lead-github-handle
/.modernisation/gates/        @lead-github-handle
/.claude/                     @lead-github-handle
```
