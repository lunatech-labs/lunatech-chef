---
name: modernise-switch
description: Step 4 of the Lunatech legacy modernisation. Prepares the data migration, the switch mechanism chosen in step 2, the rollback, the hardening checklist and the handover pack. Produces runbooks and scripts for humans to rehearse and pilot; never executes a production cut-over. In a team, each part has one owner and is reviewed by someone else. Run after gate 3.
argument-hint: "[data | switch | rollback | harden | handover | all]"
disable-model-invocation: true
---

# Step 4: Switch

Goal: move the data, switch with a way back, secure it, and hand over. Claude prepares scripts, runbooks, checklists and reports. **People rehearse, pilot the go-live and own the sign-offs. Claude never runs anything against production.**

## Operating rules
1. AI proposes, humans decide. Rehearsal results, go/no-go and handover acceptance are `HUMAN CHECKPOINT`s. Never record them for someone who did not say so.
2. Never touch production or any real external system. Scripts you write are for staging or local use and say so in their header.
3. Never copy secrets or personal data into the repo.
4. Never invent facts. Cite the ADR and file behind each step.
5. One variable at a time: the switch changes the system in use, not the behaviour.
6. One part, one owner, one branch (`switch/<part>`). Write only the files of your part and your section of the registers. `runbook.md` is the lead's: it links the parts and holds the go/no-go checklist. Never commit on the base branch. Propose a commit when a part is complete, push and open a pull request only when asked. Never approve or merge.

## Who does what

Claude prepares. People rehearse, run the go-live and own the sign-offs.

| Seat | In this step |
|---|---|
| Lead | Gives each part an owner, leads the cut-over technically, puts the runbook and the go/no-go checklist together, prepares gate 4 |
| Owner (each person) | Owns one part below, from its branch to its review: data (the data hat), switch and rollback (the DevOps hat), hardening, handover |
| Reviewer | Checks a part with `/modernise-review <part>`. Never its owner |
| Proof hat | Reviews the reconciliation checks and the hardening tests |
| Client | The business expert signs the data mapping. Operations rehearse the runbook and the rollback in staging and run the system after go-live. The decider names the go/no-go criteria and its owner in advance, and gives or withholds the green light |

The information security owner reviews the hardening and what leaves the client's environment. The delivery lead confirms the cut-over and support plan.

## Preconditions
Gate 3 signed in `STATE.md`. Find who is here (`TEAM.md`, `git config user.email`). Read all ADRs (especially 2, 3 and 4), `backlog.md`, `known-defects.md`, `parity.md`, `context/`. The lead sets step 4 `in progress` and writes who owns which part in the "Lanes" table of `TEAM.md` (**HUMAN CHECKPOINT:** the lead confirms). Without an argument, take the part this person owns; `all` runs every part in the order below, for one person working alone. Each part ends the same way: run the `modernise-reviewer` agent on it, propose a commit, a push and a pull request "Step 4: <part>", and tell the part's reviewer the command `/modernise-review <part>`.

## Data (only if the ADRs say new model or separate database)
Write `.modernisation/data-migration.md` and the scripts:
1. Classify data in four categories, migrated in this order: **reference**, **master**, **transactional**, **in-flight** (work started in legacy and not finished).
2. Mapping legacy to target, field by field, with transformation rules. **HUMAN CHECKPOINT: the mapping is signed off by the business.**
3. Migration scripts, idempotent, with a dry-run mode, plus **reconciliation queries** (counts, sums, business checks) comparing both sides after each category.
4. Rehearsal plan on a copy of the data: expected duration, how to verify. Record results the user reports; do not make them up.
If same model and shared database, say so and skip, recording the read/write constraint during a double run.

## Switch
Implement and document the choice in ADR-003 in `.modernisation/runbook/switch.md`:
- **Big bang**: ordered cut-over checklist, freeze window, smoke tests.
- **Step by step**: router or proxy configuration sending one feature at a time, order of features, per-feature smoke test.
- **Double run**: the three rules. *One clock*: new scheduler off, jobs triggered by the legacy run or replayed from captured inputs. *Stub the outside world*: shadow mode sends emails to a sink and partner calls to recording mocks. *One flag to flip*: at cut-over the roles swap and legacy becomes shadow. Also write the **daily variance report** script comparing outputs, with the three outcomes: match or acceptable difference, known legacy defect reproduced, parity defect that blocks go-live.
Smoke tests live in `.modernisation/smoke/` and must run in staging.

## Rollback
In `.modernisation/runbook/rollback.md`, document the option chosen in ADR-004: backup and restore command with the timing measured in staging; or reverse sync design and test; or the fix-forward conditions. Always include: the **point of no return**, who decides to roll back, and until when. Write the rollback steps as a numbered, copy-pasteable list.

## Harden
Run a hardening pass on the new code and write `.modernisation/hardening.md`: dependency and vulnerability scan with the stack's tooling, secrets and configuration review, authentication and authorisation parity against the inventory (who gets in, what they may see), input validation, logging and observability against the conventions in `context/02-build.md`, performance against any baseline the user can give. Run the built-in security review if available. List findings with severity; fixing them is allowed only if it does not change observable behaviour, otherwise log a defect or a documented exception.

## Go / no-go (the lead)
Write `.modernisation/runbook.md`: the order of the day with links to `runbook/switch.md` and `runbook/rollback.md`, and the go/no-go checklist with the criteria from ADR-004 and the named owner. Include: parity 100 percent on golden datasets, variance report clean, backup taken and restore timed, runbook rehearsed in staging, hardening findings closed or accepted, support rota for the first days.
**HUMAN CHECKPOINT: the rehearsal.** Tell the user which runbook sections must be rehearsed in staging and ask them to report the outcome. Do not mark rehearsed without it.

## Handover
Assemble `.modernisation/handover/`: context pack (all three layers, up to date), runbook, known-defects list and `improvement-backlog.md` (cleaned, typed and suggested priorities) as the improvement release backlog, architecture and decision records, how to run the parity suite, a short "day 2" guide (monitoring, common failures), and a training outline for the client team. Finish with a one-page final report: scope delivered, parity result, known defects, improvement backlog headlines, risks left open.
Then draft `.modernisation/retro.md` from `templates/retro.md`, using the gate reports, the dashboard and estimate against actual. **HUMAN CHECKPOINT:** the team corrects it and adds what the data cannot show; do not present it as final until they say so. Copy the final retro to `handover/` only if the client agrees; it also goes to Lunatech to improve the kit.
**HUMAN CHECKPOINT:** ask the client-side owner to accept the handover pack.

When every part is merged, the lead updates `STATE.md` (step 4 `waiting for gate`, one milestone line). The next command is `/modernise-gate 4`.

**Exit criteria for the gate:** every part reviewed by someone who is not its owner; data reconciled with no unexplained variance (or not applicable); rollback tested and timed; runbook rehearsed in staging; hardening checklist done; go/no-go criteria and owner confirmed; handover pack delivered, with the improvement backlog and a team-corrected retrospective.
