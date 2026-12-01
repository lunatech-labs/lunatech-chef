---
name: modernise-build
description: Step 3 of the Lunatech legacy modernisation. Rebuilds one migration unit at a time in the target stack, parity tests first, never touching legacy code, keeping known bugs and logging them. Run repeatedly, once per unit, after gate 2.
argument-hint: "[unit id | next | all-status]"
disable-model-invocation: true
---

# Step 3: Build and prove

Goal: rewrite unit by unit, with the tests as the contract. Claude writes the harness, the tests and the code. People choose the cases, sign off the comparison rules, and review before anything merges. A regression stops the merge.

## Operating rules
1. AI proposes, humans decide. Review of each unit's result is a `HUMAN CHECKPOINT`. Never mark a unit accepted for a person who did not say so.
2. **Never modify legacy code.** New code goes where the layout in `context/02-build.md` says.
3. **Keep the bugs.** If the legacy is wrong, reproduce it and log it in `known-defects.md`. Never silently fix. Improvements, debt and "while you are at it" ideas go to `improvement-backlog.md`, not into the unit. If a golden expectation itself looks wrong, stop and ask.
4. Never invent facts. Cite `file:line` for legacy behaviour you reproduce.
5. Never touch production, send real emails, or call real partners from tests. Never commit or push unless asked.
6. **Degraded output is a sizing signal, not a prompting problem.** If you follow the conventions on the first files then drift, invent dependencies that do not exist, or stop applying a rule you applied earlier, stop the run and shrink the unit. Do not add instructions.

## Who does what

The author of a unit never accepts it alone. Claude writes, people prove and accept.

| Who | In this step |
|---|---|
| Client sponsor | Gate 3: accept the build |
| Client decision owner | Decides exceptions |
| Client business experts | Review demos, answer on differences, sign comparison rules that change |
| Medior engineer | Owns a unit end to end: brief, directs Claude, parity tests first, proposes acceptance with evidence |
| Senior engineer (tech lead hat) | Reviews everything before it merges, accepts units (with the client for business behaviour), cuts units |
| Junior engineer | Runs the parity suite and triages differences (match, known defect, parity defect), proposes the classification, reviews diffs with the checklist, fixes new code under review; the senior confirms |
| Second engineer | Verifies the human-written evidence: parity table, masks, tests written by the unit's author |
| QA (shared across projects) | Reviews only the tests written by the AI and samples the classified differences; does not review tests QA wrote |
| Target agents (`modernise-target-stack`, `modernise-target-architect`) | Build mode writes units and architecture scaffolding in the new-code location, review mode checks them; the agent that wrote something never reviews it; neither approves |
| Reviewer agent | A second read before the human; never approves |
| PO | Keeps scope honest, coordinates acceptance, feeds `improvement-backlog.md` |
| Engineer with the DevOps hat | Runs the parity pipeline on every commit |
| Delivery lead | Compares estimate and actual |
| Scrum master | Weekly status, demos, protects review and mentoring time |

## Preconditions
Gate 2 signed in `STATE.md`. Read `backlog.md`, `context/01-system.md`, `context/02-build.md`, all ADRs, `parity.md`. Set step 3 `in progress`. With `all-status` argument, just print the backlog status and stop.

## Per unit

### 1. Choose
Take the unit given, else the next in `backlog.md` whose dependencies are done. The first unit is the **pilot**.

### 2. Write the brief
Create `.modernisation/briefs/<unit>.md` from `.modernisation/templates/brief.md`. A brief **points, summarises, does not paste**: legacy source by path; dependencies outside the unit as interface contracts (inputs, outputs, side effects, invariants), never as source; already translated units through one gold example, not a list; each applicable ADR with its one-line instruction. If the brief cannot be understood without the source of several other programs, the unit was cut wrongly: split it in `backlog.md` and ask the user.

### 3. Parity tests first
Build or extend the parity harness: for every golden input of the unit, run old and new at the agreed level, with the masks from `parity.md`. The legacy side runs from the stored expected outputs unless the user set up a local legacy to replay. Show the list of cases per interface and the masks used.
**HUMAN CHECKPOINT (pilot, and whenever comparison rules change):** ask the user to confirm the cases and masks before writing the implementation. Record the parity test command in `parity.md` and in `context/02-build.md`.
If the ADRs opted in to the spec uplift, also write behaviour scenarios (one per rule path), contract tests for interfaces, and property-based tests for the invariants, each referencing the rule or contract it comes from.

### 4. Implement
Translate the unit in the target stack following the standards. Smallest change that makes the tests pass. Reproduce known defects that touch this unit. No refactoring beyond the agreed shape.

### 5. Prove
Run the parity suite. Iterate until the unit is green on its golden datasets. For every difference decide, and say which:
- **Match** or acceptable by the agreed masks.
- **Known legacy defect reproduced**: log it, link it.
- **Parity defect**: fix the new code. Never relax a mask to get green. If a mask seems wrong, stop and ask.
First time only, propose a CI job running the parity suite on every commit and ask before adding it.

### 6. Independent check, report and review
Write a short unit report in the brief file: tests run and passed, defects logged, open questions. Update `backlog.md` (unit `built`), `inventory.md` (rebuilt marker), `STATE.md`. If this is the pilot, fill the "Gold example" section of `context/02-build.md` with the unit's path and why it is a good example.

**Target agents.** Implementation may be done by Claude directly or by the `modernise-target-stack` agent in build mode (one unit, brief and parity tests first; the architecture scaffolding and boundary checks come from `modernise-target-architect` in build mode, usually before the pilot unit). Before writing a brief, run `modernise-target-stack` in review mode on it. The agent that wrote a unit never reviews it: after a build-mode run, run `modernise-target-architect` in review mode on the unit. Both agents are bound by the guard: they write only in the new-code location.

**Independent check.** Before the human looks, run the `modernise-reviewer` agent on this unit (name the unit id in the prompt). It checks, with fresh eyes, that legacy code is untouched, citations are real, no mask was widened, every difference is classified and known defects are logged. Put its findings in the unit report as they are. Fix every blocker and major finding, then run it again. If the agent is not installed, say so and tell the user the independent check was skipped.

**HUMAN CHECKPOINT:** show the user the reviewer's verdict and findings, the diff and the report. Only on their yes mark the unit `accepted`. The reviewer never accepts a unit. Suggest a commit message but do not commit unless asked (the guard will ask the user to confirm a commit anyway).

## When all units are accepted
Print coverage (golden datasets covered, units accepted, known defects count) and tell the user the next command is `/modernise-gate 3`.

**Exit criteria for the gate:** every in-scope unit accepted; 100 percent pass on the golden datasets; parity suite wired into CI; known-defects list reviewed by the client; if opted in, the specs pass too.
