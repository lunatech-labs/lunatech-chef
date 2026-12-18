# Unit UNIT-ID: title

| | |
|---|---|
| **Owner** | (name, lane) |
| **Reviewer** | (name; never the owner) |
| **Status** | todo |
| **Branch** | `unit/UNIT-ID-slug` |
| **Depends on** | (unit IDs; all accepted on the base branch before this one starts) |

Status values: `todo`, `in progress`, `in review`, `sent back`, `accepted`. This file is the unit's single record: the brief, the owner's report and the reviewer's review. Only the owner and the reviewer write here, so it never conflicts with anyone else's work.

## Brief

A brief points, it does not paste. If it needs the source of other programs to be understood, the unit was cut in the wrong place: stop and tell the lead.

### Unit
- **Legacy source (by path, not pasted):**
- **Interfaces covered (inventory IDs):**
- **Module summary:** `.modernisation/modules/MODULE-ID.md`

### Rules that apply
- Business rules: (IDs from `rules.md`)
- Known defects to reproduce: (IDs from `known-defects.md`)

### Dependencies outside the unit
Interface contracts only: inputs, outputs, side effects, invariants.

### Target
- **Architecture and standards:** `.modernisation/context/02-build.md`
- **Decisions that apply:** (ADR IDs, with their one-line instruction)
- **Gold example:** (one already translated unit, or "none yet, this is the pilot")

### Proof
- **Golden datasets:** (folders under `golden/`)
- **Parity rules:** `.modernisation/parity.md`. A mask that is missing there is not added here: it is its own pull request.
- **Definition of done:** parity tests green on these datasets with the signed masks only, no change to legacy code, known defects reproduced and logged, reviewed by someone who is not the owner.

### Spec uplift (only if opted in)
Behaviour scenarios, contract tests and property tests, each referencing the rule or contract it came from.

## Report (by the owner)

- **Cases and comparison:** (cases per interface, masks used; all already in `parity.md`)
- **Tests:** (command, passed over total, when)
- **Break-it check:** (how many deliberate changes to the new code were tried, how many a test caught; all removed)
- **Differences:** (each one classified: match, known defect reproduced with its ID, parity defect fixed)
- **Logged on the way:** (defect, question and improvement IDs)
- **Not run, not checked:**

## Review (by the reviewer)

- **Reviewer and date:**
- **Ran the proof myself:** yes / no (command, result)
- **Reviewer agent:** (verdict, findings answered)
- **Findings:**
- **Verdict:** accepted / sent back (as stated by the reviewer; Claude never fills this alone)
