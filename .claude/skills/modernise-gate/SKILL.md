---
name: modernise-gate
description: Gate review for a Lunatech legacy modernisation step (1 to 4). Checks the exit criteria against the evidence in .modernisation/, writes a gate report, and records the human's decision to continue, adjust or stop. Claude prepares the evidence; only a human signs.
argument-hint: "<1|2|3|4>"
disable-model-invocation: true
---

# Gate review

Each step ends with a gate: the client can **stop, adjust or continue**. Claude gathers evidence and presents it. Claude never signs, and never writes a name against a decision the person did not state in chat.

## Who does what

| Who | At a gate |
|---|---|
| Client sponsor | Decides: continue, adjust or stop. The only signature |
| Client decision owner | Signs the decision records and exceptions that the gate depends on |
| Senior engineer (tech lead hat) | Prepares the evidence and presents it with Claude; never signs for the client |
| QA (shared) and a second engineer | Independent check of the evidence before the gate |
| Scrum master | Schedules the gate review and makes sure no checkpoint was skipped |
| Delivery lead | Confirms estimate against actual and any change of scope or price |
| Claude and the reviewer agent | Gather evidence, flag gaps, write the gate report. Never decide, never sign |

## Procedure
1. Read the step number from the argument; if missing, take the step marked `waiting for gate` in `.modernisation/STATE.md`. If none, say so and stop.
2. Check the exit criteria of that step below, one by one, **from the files**, not from memory. Run the parity command (recorded in `parity.md`) when the criterion needs it, locally only. Mark each criterion `pass`, `fail` or `not measurable`, with the evidence (file, number).
2b. **Independent check.** Run the `modernise-reviewer` agent for this gate (name the gate number in the prompt) and include its findings and its "not checked" list in the report. For gates 3 and 4 its legacy-untouched check against the baseline commit is a criterion: any change to legacy code is a `fail` unless a documented exception covers it. If the agent is not installed, mark those criteria `not measurable` and say why.
3. Write `.modernisation/gates/gate-N.md` from `.modernisation/templates/gate.md`, with gaps and risks listed honestly. Do not soften a fail.
4. Show the table to the user in the chat.
5. **HUMAN CHECKPOINT:** ask with AskUserQuestion: *continue* (gate signed), *adjust* (name what must change, step stays open), *stop*. If *continue* with failing criteria, require the user to state each accepted gap and record it as accepted.
6. If the user continues, ask for the signatory's name and role (the client sponsor or project lead for the client, plus the Lunatech lead). Record exactly what they state. Update `STATE.md` (step `gate signed`, signatory, date) and tell them the next command. If *adjust* or *stop*, record that and what is needed.

## Exit criteria

### Gate 1: Understand
- Inventory confirmed by a human; no in-scope item left `UNCONFIRMED`.
- Every in-scope module documented (`modules/`).
- Business rules reviewed by the business.
- Golden datasets exist for every in-scope interface, or the gaps are accepted in writing.
- Parity table signed.
- Risk register present.
- Context pack layer 1 reviewed by the architect, the AI engineer and a client expert.

### Gate 2: Decide
- Four decision records accepted, each with a named human decider.
- Delivery backlog with a pilot unit and estimates marked for delivery to confirm.
- Context pack layer 2 written.
- The spec uplift choice recorded.
- Owner of go/no-go named.

### Gate 3: Build and prove
- Legacy code untouched since the baseline commit (reviewer check), apart from documented exceptions.
- Every in-scope unit accepted by a human.
- 100 percent pass on the golden datasets (run the suite now and attach the result).
- Parity suite runs in CI on every commit.
- Known-defects list reviewed by the client.
- If opted in, the executable specs pass as well.
- Gold example and context pack up to date.

### Gate 4: Switch
- Data reconciled with no unexplained variance, or not applicable.
- Rollback tested and timed in staging.
- Runbook rehearsed in staging, reported by the human.
- Hardening checklist done, findings closed or accepted.
- Go/no-go criteria and owner confirmed.
- Handover pack delivered and accepted, with the improvement backlog and a team-corrected retro (`retro.md`).
