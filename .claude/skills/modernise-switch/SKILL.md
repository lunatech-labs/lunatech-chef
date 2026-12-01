---
name: modernise-switch
description: Step 4 of the Lunatech legacy modernisation. Prepares the data migration, the switch mechanism chosen in step 2, the rollback, the hardening checklist and the handover pack. Produces runbooks and scripts for humans to rehearse and pilot; never executes a production cut-over. Run after gate 3.
argument-hint: "[data | switch | rollback | harden | handover | all]"
disable-model-invocation: true
---

# Step 4: Switch

Goal: move the data, switch with a way back, secure it, and hand over. Claude prepares scripts, runbooks, checklists and reports. **People rehearse, pilot the go-live and own the sign-offs. Claude never runs anything against production.**

## Operating rules
1. AI proposes, humans decide. Rehearsal results, go/no-go and handover acceptance are `HUMAN CHECKPOINT`s. Never record them for someone who did not say so.
2. Never touch production or any real external system. Scripts you write are for staging or local use and say so in their header.
3. Never copy secrets or personal data into the repo. Never commit or push unless asked.
4. Never invent facts. Cite the ADR and file behind each step.
5. One variable at a time: the switch changes the system in use, not the behaviour.

## Who does what

Claude prepares. People rehearse, run the go-live and own the sign-offs.

| Who | In this step |
|---|---|
| Client sponsor | Gate 4: close the project |
| Client decision owner and go/no-go owner | Names the criteria and the owner in advance, gives or withholds the green light |
| Client business experts | Sign the data mapping, take part in acceptance |
| Operations (client) | Rehearse the runbook and rollback in staging, run the system after go-live |
| Senior engineer (tech lead hat) | Leads the cut-over technically, reviews the hardening findings |
| Engineer with the data hat | Mapping, migration scripts, reconciliation queries |
| Engineer with the DevOps hat | Timed restore, shadow mode, rollback rehearsal, deployment, runbook |
| Junior engineer | Reconciliation queries, smoke tests, the day-2 guide, notes what did not work in the rehearsal |
| Engineer with the trainer hat | Trains the client team from the handover pack |
| QA (shared) | Reviews the AI-written reconciliation checks and hardening tests |
| PO | Prepares acceptance, curates `improvement-backlog.md` |
| Delivery lead | Confirms the cut-over and support plan |
| Scrum master | Schedules the rehearsals, runs the go-live cadence, runs the retrospective |
| Information security owner | Reviews hardening and what leaves the client's environment |

## Preconditions
Gate 3 signed in `STATE.md`. Read all ADRs (especially 2, 3 and 4), `backlog.md`, `known-defects.md`, `parity.md`, `context/`. Set step 4 `in progress`. Argument selects a part; default `all`, in the order below.

## Data (only if the ADRs say new model or separate database)
Write `.modernisation/data-migration.md` and the scripts:
1. Classify data in four categories, migrated in this order: **reference**, **master**, **transactional**, **in-flight** (work started in legacy and not finished).
2. Mapping legacy to target, field by field, with transformation rules. **HUMAN CHECKPOINT: the mapping is signed off by the business.**
3. Migration scripts, idempotent, with a dry-run mode, plus **reconciliation queries** (counts, sums, business checks) comparing both sides after each category.
4. Rehearsal plan on a copy of the data: expected duration, how to verify. Record results the user reports; do not make them up.
If same model and shared database, say so and skip, recording the read/write constraint during a double run.

## Switch
Implement and document the choice in ADR-003 in `.modernisation/runbook.md`:
- **Big bang**: ordered cut-over checklist, freeze window, smoke tests.
- **Step by step**: router or proxy configuration sending one feature at a time, order of features, per-feature smoke test.
- **Double run**: the three rules. *One clock*: new scheduler off, jobs triggered by the legacy run or replayed from captured inputs. *Stub the outside world*: shadow mode sends emails to a sink and partner calls to recording mocks. *One flag to flip*: at cut-over the roles swap and legacy becomes shadow. Also write the **daily variance report** script comparing outputs, with the three outcomes: match or acceptable difference, known legacy defect reproduced, parity defect that blocks go-live.
Smoke tests live in `.modernisation/smoke/` and must run in staging.

## Rollback
Document the option chosen in ADR-004: backup and restore command with the timing measured in staging; or reverse sync design and test; or the fix-forward conditions. Always include: the **point of no return**, who decides to roll back, and until when. Write the rollback steps as a numbered, copy-pasteable list.

## Harden
Run a hardening pass on the new code and write `.modernisation/hardening.md`: dependency and vulnerability scan with the stack's tooling, secrets and configuration review, authentication and authorisation parity against the inventory (who gets in, what they may see), input validation, logging and observability against the conventions in `context/02-build.md`, performance against any baseline the user can give. Run the built-in security review if available. List findings with severity; fixing them is allowed only if it does not change observable behaviour, otherwise log a defect or a documented exception.

## Go / no-go
Write the go/no-go checklist in `runbook.md` with the criteria from ADR-004 and the named owner. Include: parity 100 percent on golden datasets, variance report clean, backup taken and restore timed, runbook rehearsed in staging, hardening findings closed or accepted, support rota for the first days.
**HUMAN CHECKPOINT: the rehearsal.** Tell the user which runbook sections must be rehearsed in staging and ask them to report the outcome. Do not mark rehearsed without it.

## Handover
Assemble `.modernisation/handover/`: context pack (all three layers, up to date), runbook, known-defects list and `improvement-backlog.md` (cleaned, typed and suggested priorities) as the improvement release backlog, architecture and decision records, how to run the parity suite, a short "day 2" guide (monitoring, common failures), and a training outline for the client team. Finish with a one-page final report: scope delivered, parity result, known defects, improvement backlog headlines, risks left open.
Then draft `.modernisation/retro.md` from `templates/retro.md`, using the gate reports, the dashboard and estimate against actual. **HUMAN CHECKPOINT:** the team corrects it and adds what the data cannot show; do not present it as final until they say so. Copy the final retro to `handover/` only if the client agrees; it also goes to Lunatech to improve the kit.
**HUMAN CHECKPOINT:** ask the client-side owner to accept the handover pack.

Update `STATE.md` (step 4 `waiting for gate`) and tell the user the next command is `/modernise-gate 4`.

**Exit criteria for the gate:** data reconciled with no unexplained variance (or not applicable); rollback tested and timed; runbook rehearsed in staging; hardening checklist done; go/no-go criteria and owner confirmed; handover pack delivered, with the improvement backlog and a team-corrected retrospective.
