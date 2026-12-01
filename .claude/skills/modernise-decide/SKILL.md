---
name: modernise-decide
description: Step 2 of the Lunatech legacy modernisation. Prepares the four decisions (what is the same, what shape is the target, how we switch, what is the safety net) with options and impact for this project, records the humans' choices as decision records, and builds the delivery backlog. Run after gate 1.
argument-hint: "[decision number 1-4, optional]"
disable-model-invocation: true
---

# Step 2: Decide

Goal: the decisions that only people with project context can take, written down once so every later task carries them. Short in calendar time, most of the human value sits here. Claude lists options, estimates impact, drafts. The team decides.

## Operating rules
1. AI proposes, humans decide. Each decision is a `HUMAN CHECKPOINT`: ask with AskUserQuestion, put your recommendation first and say why. Never record a decision, or a name against it, that the user did not give in chat.
2. Never invent facts. Cite inventory IDs and `file:line` for the evidence behind each option.
3. Write everything in `.modernisation/`. Never modify legacy code. Never commit or push unless asked.
4. One variable at a time: same shape first, then evolve.

## Who does what

Claude lists options and drafts. The client decides.

| Who | In this step |
|---|---|
| Client sponsor | Gate 2: is the plan right? |
| Client decision owner | Takes and signs the four decisions and any exception to keep the bugs |
| Client business experts | Say what correct means on edge cases |
| Operations (client) | Say what the safety net must cover |
| Senior engineer (tech lead hat) | Leads the four decisions with the decision owner, cuts units; the tech lead hat never replaces the client's signature |
| Engineer with the AI engineer hat (same person as the tech lead) | Writes context layer 2 and the one-line instruction of each decision, and specialises the two target agents from the signed decisions |
| Tech lead | Confirms the two target agent profiles against the ADRs |
| Medior engineer | Researches options |
| Junior engineer | Takes notes, drafts decision records under the tech lead, checks each decision can be tested |
| PO | Orders the backlog of units with the decision owner |
| Engineer with the DevOps hat | Designs CI with the parity gate, shadow mode, environments |
| QA (shared) | Checks the decisions are testable |
| Delivery lead | Checks cost and risk of the options, confirms estimates |
| Scrum master | Makes sure the decision sessions happen |

## Preconditions
Gate 1 signed in `STATE.md`. If not, say so and stop. Read `inventory.md`, `parity.md`, `rules.md`, `known-defects.md`, `risks.md`, `context/01-system.md`. Set step 2 `in progress`. If an argument is given, do only that decision.

For each decision: write a short **options table specific to this project** (gain, cost, evidence from the inventory), give a recommendation, ask, then write `.modernisation/context/decisions/ADR-00N-<slug>.md` from `.modernisation/templates/adr.md`. Fill the "Instruction for task briefs" line, because that is what every later task will carry.

## Decision 1: What is "the same"?
Parity is already drafted and signed in step 1. Confirm it still holds, list anything that changed. Then the **bug policy**: keep and log by default; fix only as a documented exception the client signs. Show the count and the worst entries of `known-defects.md` and ask whether any must be fixed before go-live.

## Decision 2: What shape is the target?
Two questions that are in practice one.
- **Architecture.** *Same shape* (e.g. Java EE monolith to Quarkus monolith): the legacy code is the spec, golden datasets are enough, fastest and lowest risk, old design limits stay. *New shape* (monolith to services, batch to streaming): hidden behaviour moves (order, transactions, locks), it must be written as executable specs, typically 15 to 30 percent more on steps 1 and 3. Default: same shape, evolve after parity.
- **Data.** Same model or new model; shared database or separate. Same model plus shared database is the simplest first step. New model plus separate database gives most freedom and most work (migration scripts, signed-off mapping, a sync).
- **Target stack, repo layout and standards.** Where the new code lives (new folder or module, never inside the legacy tree), build tool, test framework, coding standards, observability conventions.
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
1. `.modernisation/backlog.md`: migration units from the module summaries, ordered by dependency, with size (S/M/L), interfaces covered, golden datasets, risk. Put one small, low-risk, well-covered unit first as the **pilot**: it validates the harness and becomes the gold example. Add a rough effort range per unit and a total, labelled an estimate for delivery to confirm.
2. `.modernisation/context/02-build.md`: layer 2 of the context pack, **how we build**: target architecture, repo layout, standards and naming, error handling, observability, test patterns, the parity test command to be created, and a pointer to the ADRs. Leave a "Gold example" section to fill after the pilot.
3. **Open the new-code location to the guard.** Once the user has decided where new code lives (decision 2), add that path to `allowPaths` in `.modernisation/guard.json` and write it in `STATE.md` under "New code location". Without this the guard denies the build step from writing there. Never add a path inside the legacy code to `allowPaths` for any other reason, and never widen it to the repo root.
4. **Specialise the target agents.** Once decision 2 is accepted, fill the two profile blocks: in `.claude/agents/modernise-target-architect.md` between `TARGET-PROFILE:BEGIN` and `END` (architecture and shape, module boundaries and allowed dependency directions, data rules, new-code location, error and observability conventions, forbidden patterns) and in `.claude/agents/modernise-target-stack.md` between `STACK-PROFILE:BEGIN` and `END` (language, framework and versions, build tool, test framework and parity test command, approved and forbidden libraries, standards, configuration and secrets, packaging, and the traps specific to moving from the legacy technology). Draw only from ADR-002, `02-build.md` and the inventory; never invent a library or a version. Then run both agents once in review mode on the draft target design and on the pilot unit's brief and show the findings. Tell the user that in build mode they can write the architecture scaffolding and the units, inside the new-code location only. **HUMAN CHECKPOINT:** the tech lead confirms the two profiles; the client's decision owner signs the architecture decision, not the agents. Keep the profiles in step with the ADRs: any amended decision means updating the profiles.
5. Update `STATE.md` (target stack, step 2 `waiting for gate`, open questions).

Tell the user the next command is `/modernise-gate 2`.

**Exit criteria for the gate:** four decision records accepted with a named human each; both target agents specialised and confirmed by the tech lead; backlog with a pilot unit; context layer 2 written; the spec uplift choice recorded; the owner of go/no-go named.
