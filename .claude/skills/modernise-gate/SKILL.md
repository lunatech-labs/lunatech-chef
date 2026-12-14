---
name: modernise-gate
description: Gate review for a Lunatech legacy modernisation step (1 to 4). Checks the exit criteria against the evidence in .modernisation/, including who reviewed whose work, writes a gate report, and records the human's decision to continue, adjust or stop. Run by the lead. Claude prepares the evidence; only a human signs.
argument-hint: "<1|2|3|4>"
disable-model-invocation: true
---

# Gate review

Each step ends with a gate: the client can **stop, adjust or continue**. Claude gathers evidence and presents it. Claude never signs, and never writes a name against a decision the person did not state in chat.

## Who does what

| Seat | At a gate |
|---|---|
| Client decider | Decides: continue, adjust or stop. The only signature that opens the next step |
| Lead | Runs this skill on the base branch, presents the evidence with Claude, signs for Lunatech; never signs for the client |
| Proof hat, or a second person | Independent check of the evidence before the gate |
| Everyone | Has nothing left on a branch: what is not merged is not in the gate |
| Claude and the reviewer agent | Gather evidence, flag gaps, write the gate report. Never decide, never sign |

The delivery lead confirms estimate against actual and any change of scope or price.

## Procedure
1. Find who is here (`TEAM.md`, `git config user.email`); a gate is prepared by the lead. Read the step number from the argument; if missing, take the step marked `waiting for gate` in `.modernisation/STATE.md`. If none, say so and stop. Run `git fetch` and work on the up-to-date base branch, on a branch `shared/gate-N` for the report: list the work branches of this step that are not merged, they are not part of the evidence.
2. Check the exit criteria of that step below, one by one, **from the files**, not from memory. Run the verify command (recorded in `parity.md`) when the criterion needs it, locally only. Mark each criterion `pass`, `fail` or `not measurable`, with the evidence (file, number).
2b. **Independent check.** Run the `modernise-reviewer` agent for this gate (name the gate number in the prompt) and include its findings and its "not checked" list in the report. For gates 3 and 4 its legacy-untouched check against the baseline commit is a criterion: any change to legacy code is a `fail` unless a documented exception covers it. If the agent is not installed, mark those criteria `not measurable` and say why.
2c. **Independence.** Fill the "Independence" table of the report: for each lane, unit or part of this step, its owner and who reviewed it. List as a gap, by name, anything accepted by its own author, and any case where the same person holds a client seat and a Lunatech seat. A gap is not a fail by itself: the person who signs accepts it or not.
3. Write `.modernisation/gates/gate-N.md` from `.modernisation/templates/gate.md`, with gaps and risks listed honestly. Do not soften a fail.
4. Show the table to the user in the chat.
5. **HUMAN CHECKPOINT:** ask the human (the ask-user tool if there is one, else a plain question in chat): *continue* (gate signed), *adjust* (name what must change, step stays open), *stop*. If *continue* with failing criteria, require the user to state each accepted gap and record it as accepted.
6. If the user continues, ask for the signatory's name and role (the client's decider, plus the Lunatech lead). Record exactly what they state. If the decider is not at the keyboard and the lead reports their decision, record it as reported by the lead, with the date. Update `STATE.md` (step `gate signed`, signatory, date, one milestone line) and tell them the next command. If *adjust* or *stop*, record that and what is needed. Propose a commit and a pull request "Gate N".

## Exit criteria

### Gate 1: Understand
- Inventory confirmed by a human; no in-scope item left `UNCONFIRMED`.
- Every in-scope module documented (`modules/`).
- Every lane reviewed by someone who is not its owner, and merged.
- Business rules reviewed by the business.
- Golden datasets exist for every in-scope interface, or the gaps are accepted in writing.
- Parity table signed.
- Risk register present.
- Context pack layer 1 reviewed by the lead, a second person of the team and a client expert.

### Gate 2: Decide
- Four decision records accepted, each with a named human decider.
- Delivery backlog with a pilot unit, waves, an owner and a different reviewer for every unit, and estimates marked for delivery to confirm.
- Every in-scope inventory item is covered by a unit.
- Both target agents specialised and confirmed by the lead.
- Context pack layer 2 written.
- The spec uplift choice recorded.
- Owner of go/no-go named.

### Gate 3: Build and prove
- Legacy code untouched since the baseline commit (reviewer check), apart from documented exceptions.
- Every in-scope unit accepted by a human who is not its owner, and merged.
- 100 percent pass on the golden datasets (run the suite now and attach the result).
- The verify command runs in CI on every pull request to the base branch.
- Known-defects list reviewed by the client.
- If opted in, the executable specs pass as well.
- Gold example and context pack up to date.

### Gate 4: Switch
- Every part reviewed by someone who is not its owner, and merged.
- Data reconciled with no unexplained variance, or not applicable.
- Rollback tested and timed in staging.
- Runbook rehearsed in staging, reported by the human.
- Hardening checklist done, findings closed or accepted.
- Go/no-go criteria and owner confirmed.
- Handover pack delivered and accepted, with the improvement backlog and a team-corrected retro (`retro.md`).
