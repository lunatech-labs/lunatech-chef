---
name: modernise-decide
description: Step 2 of the Lunatech legacy modernisation. Prepares the four decisions (what is the same, what shape is the target, how we switch, what is the safety net) with options and impact for this project, records the humans' choices as decision records, and builds the delivery backlog with an owner and a reviewer per unit. In a team, one person prepares each decision and one session decides. Run after gate 1.
argument-hint: "[decision number 1-4 to prepare, or plan]"
disable-model-invocation: true
---

# Step 2: Decide

Goal: the decisions that only people with project context can take, written down once so every later task carries them. Short in calendar time, most of the human value sits here. Claude lists options, estimates impact, drafts. The team decides.

## Operating rules
1. AI proposes, humans decide. Each decision is a `HUMAN CHECKPOINT`: ask the human (the ask-user tool if there is one, else a plain question in chat), put your recommendation first and say why. Never record a decision, or a name against it, that the person did not give in chat.
2. Never invent facts. Cite inventory IDs and `file:line` for the evidence behind each option.
3. Write everything in `.modernisation/`. Never modify legacy code.
4. One variable at a time: same shape first, then evolve.
5. Everything this step writes is shared. It is written on a branch and reaches the base branch through a pull request the lead approves. Never commit on the base branch, never approve or merge.

## Who does what

| Seat | In this step |
|---|---|
| Lead | Leads the four decisions with the decider, cuts the units, assigns owners and reviewers, writes context layer 2, specialises the target agents, prepares gate 2. Never signs for the client |
| Owner (each person) | Prepares one decision: the options table with the evidence. Says whether the units they are given can be built and proven alone |
| Proof hat | Checks that each decision can be tested |
| Client | The decider takes and signs the four decisions and any exception to "keep the bugs". The business expert says what correct means on edge cases. Operations say what the safety net must cover |

Estimates are for the delivery lead to confirm: nobody else quotes durations or prices.

## Preconditions and which part to run
Gate 1 signed in `STATE.md`. If not, say so and stop. Find who is here (`TEAM.md`, `git config user.email`). Read `inventory.md`, `parity.md`, `rules.md`, `known-defects.md`, `risks.md`, `context/01-system.md`. Set step 2 `in progress` (the lead).

- **With a number (`/modernise-decide 3`): prepare that decision.** Anyone can. Branch `decide/adr-00N`. Write the options table specific to this project (gain, cost, evidence from the inventory) and a recommendation in `.modernisation/context/decisions/ADR-00N-<slug>.md` from `.modernisation/templates/adr.md`, status `proposed`, "Decided by" empty. Propose a commit and a pull request. With three or four people, the lead gives each person one decision to prepare, so the session starts with four tables everyone has read.
- **Without argument: the decision session**, run by the lead with the decider. Take the four decisions below one by one, from the prepared tables where they exist, then build the plan.
- **`plan`:** only the backlog and what follows (section "Delivery backlog and context").

For each decision: show the options table, give a recommendation, ask, then record the choice in the ADR with the name of the person who decided, status `accepted`. Fill the "Instruction for task briefs" line, because that is what every later task will carry. If the decider is not at the keyboard, the ADR stays `proposed` and the decision is a question addressed to them.

## Decision 1: What is "the same"?
Parity is already drafted and signed in step 1. Confirm it still holds, list anything that changed. Then the **bug policy**: keep and log by default; fix only as a documented exception the client signs. Show the count and the worst entries of `known-defects.md` and ask whether any must be fixed before go-live.

## Decision 2: What shape is the target?
Two questions that are in practice one.
- **Architecture.** *Same shape* (e.g. Java EE monolith to Quarkus monolith): the legacy code is the spec, golden datasets are enough, fastest and lowest risk, old design limits stay. *New shape* (monolith to services, batch to streaming): hidden behaviour moves (order, transactions, locks), it must be written as executable specs, typically 15 to 30 percent more on steps 1 and 3. Default: same shape, evolve after parity.
- **Data.** Same model or new model; shared database or separate. Same model plus shared database is the simplest first step. New model plus separate database gives most freedom and most work (migration scripts, signed-off mapping, a sync).
- **Target stack, repo layout and standards.** Where the new code lives (new folder or module, never inside the legacy tree; or a repository of its own, with the legacy files the tests need as a frozen copy), build tool, test framework, coding standards, observability conventions.
- **Spec uplift.** If the shape changes, explain the option: behaviour scenarios, contract tests and property-based tests from the rules and contracts, an accelerator and second opinion, never a replacement for golden datasets. If the shape is the same, say that it is not worth it.

## Decision 3: How do we switch?
No default. Weigh test coverage (use the golden dataset coverage), risk appetite and cost.
- **Big bang**: simple, fast, all risk on one day. Fits when parity is proven on every golden dataset and the team is confident.
- **Step by step**: a router sends one feature at a time to the new system; two systems live for months. Fits a large app with clear module edges.
- **Double run**: both get the same traffic, outputs compared daily; side effects and data to solve. Fits when coverage leaves doubt and outputs are critical.

If double run is chosen, also decide **who fires the jobs and sends the emails**, from the inventory (schedulers, emails, partner calls): exactly one system acts on the outside world. *One clock* (the new scheduler is off, triggered by the legacy run or replayed from captured inputs); *stub the outside world* (emails to a sink, partner calls to recording mocks); *one flag to flip* at cut-over (legacy becomes shadow and the rollback path).

## Decision 4: What is the safety net?
Rollback and go/no-go, decided before go-live.
- **Restore the backup**: snapshot before cut-over, restore timed in staging; writes after cut-over are lost unless replayed.
- **Keep legacy warm**: reverse sync from the new system; no data loss, but a sync to build and test.
- **Fix forward**: no way back; only with parity proven and a team the client trusts.
Also: the point of no return, the go/no-go criteria, and **the named owner of the green light**.

## Delivery backlog and context

Run by the lead, on a branch `decide/plan`.

1. **`.modernisation/backlog.md`** from `.modernisation/templates/backlog.md`: migration units from the module summaries, with size (S/M/L), interfaces covered, golden datasets, risk and dependencies.
   - **U-00** is the skeleton and the parity harness. **The pilot** is one small, low-risk, well-covered unit: it validates the harness and becomes the gold example. Both are wave 0.
   - **Waves.** A unit is in wave N when everything it depends on is in an earlier wave. Units of one wave can be built at the same time.
   - **Shared things first.** What several units need (time utilities, messages, filters, static assets, error pages) is a unit of its own in an early wave. A shared thing that no unit owns will be found in the middle of step 3 and stop two people at once.
   - **Coverage.** Check that every in-scope inventory item and every legacy path belongs to exactly one unit, and list what does not.
   - **Owners and reviewers.** Give each unit an owner and a reviewer from `TEAM.md`: spread each wave across the people, keep the units of one module with the person who read it in step 1 where that fits, give the high-risk units a reviewer who knows the area, and never the same person in both columns. **HUMAN CHECKPOINT: the lead confirms the assignment**, then copy it into the "Lanes" table of `TEAM.md`.
   - Add a rough effort range per unit and a total, labelled an estimate for delivery to confirm.
2. **`.modernisation/context/02-build.md`**: layer 2 of the context pack, **how we build**: target architecture, repo layout, standards and naming, error handling, observability, test patterns, and a pointer to the ADRs. Leave a "Gold example" section to fill after the pilot. Add a section **"Building in parallel"** with the three things U-00 must deliver before anyone builds a second unit: one verify command that runs everything CI runs; tests that several people, or several sessions, can run at the same time (no fixed ports, no shared database); CI that runs the verify command on every pull request to the base branch. And name the files of the new code that every unit touches (build file, configuration, routing, wiring): they are the lead's, and a unit changes them as little as it can.
3. **Open the new-code location to the guard.** Once the decider has chosen where new code lives (decision 2), add that path to `allowPaths` in `.modernisation/guard.json` and write it in `STATE.md` under "New code location". Without this the guard denies the build step from writing there. Never add a path inside the legacy code to `allowPaths` for any other reason, and never widen it to the repo root.
4. **Specialise the target agents.** Once decision 2 is accepted, fill the two profile blocks: in `.claude/agents/modernise-target-architect.md` between `TARGET-PROFILE:BEGIN` and `END` (architecture and shape, module boundaries and allowed dependency directions, data rules, new-code location, error and observability conventions, forbidden patterns) and in `.claude/agents/modernise-target-stack.md` between `STACK-PROFILE:BEGIN` and `END` (language, framework and versions, build tool, test framework and verify command, approved and forbidden libraries, standards, configuration and secrets, packaging, and the traps specific to moving from the legacy technology). Draw only from ADR-002, `02-build.md` and the inventory; never invent a library or a version. Then run both agents once in review mode on the draft target design and on the pilot unit's brief and show the findings. **HUMAN CHECKPOINT:** the lead confirms the two profiles; the client's decider signs the architecture decision, not the agents. Keep the profiles in step with the ADRs: any amended decision means updating the profiles.
5. Update `STATE.md` (target stack, step 2 `waiting for gate`, one milestone line). Propose a commit and a pull request "Step 2: decisions and plan", reviewed by one other person of the team before the lead merges.

Tell the lead the next command is `/modernise-gate 2`.

**Exit criteria for the gate:** four decision records accepted with a named human each; both target agents specialised and confirmed by the lead; backlog with a pilot unit, waves, and an owner and a different reviewer for every unit; every in-scope inventory item covered by a unit; context layer 2 written; the spec uplift choice recorded; the owner of go/no-go named.
