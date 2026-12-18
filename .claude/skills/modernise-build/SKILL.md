---
name: modernise-build
description: Step 3 of the Lunatech legacy modernisation. Rebuilds one migration unit at a time in the target stack, parity tests first, never touching legacy code, keeping known bugs and logging them. Each unit has one owner, lives on its own branch and is handed to a reviewer who is not its owner. Run by a unit's owner, once per unit, after gate 2.
argument-hint: "[unit id | next]"
disable-model-invocation: true
---

# Step 3: Build and prove

Goal: rewrite unit by unit, with the tests as the contract. Claude writes the harness, the tests and the code. People choose the cases, sign off the comparison rules, and review before anything merges. A regression stops the merge.

## Operating rules
1. AI proposes, humans decide. A unit is accepted by its reviewer, a person who is not its owner, with `/modernise-review`. This skill never marks a unit accepted.
2. **Never modify legacy code.** New code goes where the layout in `context/02-build.md` says.
3. **Keep the bugs.** If the legacy is wrong, reproduce it and log it in your section of `known-defects.md`. Never silently fix. Improvements, debt and "while you are at it" ideas go to your section of `improvement-backlog.md`, not into the unit. If a golden expectation itself looks wrong, stop and ask.
4. Never invent facts. Cite `file:line` for legacy behaviour you reproduce.
5. Never touch production, send real emails, or call real partners from tests.
6. **Degraded output is a sizing signal, not a prompting problem.** If you follow the conventions on the first files then drift, invent dependencies that do not exist, or stop applying a rule you applied earlier, stop the run and tell the lead the unit must be split. Do not add instructions.
7. **Write only this unit:** its file in `briefs/`, its new code and tests, your section of the registers. `parity.md`, `backlog.md`, `context/` and the other shared files are not changed from a unit branch.
8. Work on the unit's branch, never on the base branch. Propose a commit when a part is complete, push and open a pull request only when asked. Never approve or merge.

## Who does what

| Seat | In this step |
|---|---|
| Owner | Owns the unit end to end: brief, parity tests first, directs Claude, proves, reports, hands it to the reviewer, answers the findings |
| Reviewer | Someone who is not the owner. Runs the proof again and accepts or sends back, with `/modernise-review` |
| Lead | Builds U-00 and the pilot with the whole team, cuts and splits units, owns the shared files, takes a second look where `TEAM.md` says so |
| Proof hat | Samples the classified differences and the tests across units |
| Client | The business expert reviews demos and answers on differences. The decider signs any new mask and any exception |

## Preconditions
Gate 2 signed in `STATE.md`. Find who is here (`TEAM.md`, `git config user.email`). Read `backlog.md`, `context/01-system.md`, `context/02-build.md`, all ADRs, `parity.md`. The lead sets step 3 `in progress` when the first unit starts.

## Wave 0, together

**U-00, the skeleton and the harness** (owner: the lead). Done when the three things of "Building in parallel" in `context/02-build.md` are true: one verify command that runs everything CI runs, recorded in `parity.md`; tests that several people can run at the same time; CI that runs the verify command on every pull request to the base branch. If the CI file belongs in a path the guard protects (the legacy's own repository), write the job as text in the unit file and ask the lead to add it by hand.

**The pilot.** Build it in one session with the whole team in the room, the lead at the keyboard: everyone sees a brief being written, the cases and masks being confirmed, a difference being classified, a review. When it is accepted, fill the "Gold example" section of `context/02-build.md` with the unit's path and why it is a good example. Nobody starts another unit before U-00 and the pilot are accepted on the base branch.

## Per unit

### 1. Choose
Take the unit given, else the next unit in `backlog.md` that this person owns, that is not accepted, and whose dependencies are all accepted on the base branch. Before starting, run `git fetch`, read the status of the units on the remote `unit/` branches (`git show <branch>:.modernisation/briefs/<unit>.md`), and stop if:
- a unit `in review` names this person as its reviewer: **review before new work**. Say which, and offer `/modernise-review`;
- this person already has a unit `in progress` or `sent back`: finish it first;
- the unit belongs to someone else, or a dependency is not accepted yet: say so. Only the lead moves a unit.

### 2. Branch and brief
Cut `unit/<id>-<slug>` from the fresh base branch (ask first if the working tree is not clean). Create `.modernisation/briefs/<unit>.md` from `.modernisation/templates/brief.md`: owner and reviewer from `backlog.md`, status `in progress`. A brief **points, summarises, does not paste**: legacy source by path; dependencies outside the unit as interface contracts (inputs, outputs, side effects, invariants), never as source; already translated units through one gold example, not a list; each applicable ADR with its one-line instruction. If the brief cannot be understood without the source of several other programs, the unit was cut wrongly: stop and tell the lead, who splits it in `backlog.md`.

Run `modernise-target-stack` in review mode on the brief. Then propose a first commit and a draft pull request "<unit>: <title>": it tells the team the unit is taken and lets them watch it.

### 3. Parity tests first
Build or extend the parity harness: for every golden input of the unit, run old and new at the agreed level, with the masks from `parity.md`. The legacy side runs from the stored expected outputs unless a local legacy can replay. List the cases per interface and the masks used in the unit's report. See the tests fail for the right reason before writing the code.

- **HUMAN CHECKPOINT (pilot only):** the team confirms the cases and the masks before the implementation.
- **A mask that is not in `parity.md` is never added here.** Stop on that field, and tell the lead: a new mask is its own pull request (`shared/mask-...`), signed by the client's decider, merged before this unit goes to review. Raise it as a question meanwhile and go on with the rest of the unit.

If the ADRs opted in to the spec uplift, also write behaviour scenarios (one per rule path), contract tests for interfaces, and property-based tests for the invariants, each referencing the rule or contract it comes from.

### 4. Implement
Translate the unit in the target stack following the standards. Smallest change that makes the tests pass. Reproduce known defects that touch this unit. No refactoring beyond the agreed shape. Touch the shared files of the new code (build file, configuration, wiring) as little as possible, and merge the base branch into the unit branch before review.

Implementation may be done by Claude directly or by the `modernise-target-stack` agent in build mode (one unit, brief and parity tests first). Both are bound by the guard: they write only in the new-code location. An agent that wrote a unit never reviews it.

### 5. Prove
Run the unit's parity tests, then the whole verify command. Iterate until green. For every difference decide, and say which:
- **Match** or acceptable by the signed masks.
- **Known legacy defect reproduced**: log it, link it.
- **Parity defect**: fix the new code. Never relax a mask to get green.

**Break-it check.** A test that stays green when the code is wrong proves nothing. For each rule path of the unit, change the new code in one place, see a test go red, undo the change. Write in the report how many changes were tried and how many were caught, and check that none is left.

### 6. Hand the unit to its reviewer
1. **Independent check by the agents.** Run the `modernise-reviewer` agent on this unit (name the unit id). After a build-mode run of `modernise-target-stack`, also run `modernise-target-architect` in review mode. Fix every blocker and major finding, then run them again. If an agent is not installed, say so in the report.
2. **Report.** Fill the "Report" section of the unit file: cases and comparison, tests with the command and the result, the break-it check, every difference classified, what was logged on the way, what was not run. Set the status to `in review`.
3. **Share.** Propose a commit, a push, and marking the pull request ready. Tell the owner who the reviewer is and the command for them: `/modernise-review <unit>`.

Stop here. The owner does not accept the unit. While it waits, the owner may start their next unit, unless a review waits for them.

**One person in `TEAM.md`:** there is no reviewer. **HUMAN CHECKPOINT:** show the agents' verdict and findings, the diff and the report, and record the person's yes in the "Review" section with the words "accepted by its owner, no independent human review". The gate report lists these units.

### 7. If the unit is sent back
Read the findings in the "Review" section. Fix what they name, update the report, set the status back to `in review`, propose a commit and a push, and tell the reviewer.

## When all units are accepted
Tell the lead: every unit of `backlog.md` is `accepted` on the base branch, with the coverage (golden datasets covered, units accepted, known defects count). The next command is `/modernise-gate 3`.

**Exit criteria for the gate:** every in-scope unit accepted by someone who is not its owner; 100 percent pass on the golden datasets; the verify command runs in CI on every pull request; known-defects list reviewed by the client; if opted in, the specs pass too.
