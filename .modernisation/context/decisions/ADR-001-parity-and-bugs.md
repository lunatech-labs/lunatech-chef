# ADR-001: What is "the same", and the bug policy

- **Status:** accepted
- **Decided by:** Matheo Brise, client decider (stated in chat)
- **Date:** 2026-12-14

## Context
The parity table (`parity.md`) was drafted in step 1 and signed by the decider on 2026-12-14. It holds 8 interface-type rows and 6 project-specific mask rows. Nothing about the system changed between gate 1 and this decision. `known-defects.md` logs 21 defects (D-1-01..D-1-21), all `keep`. The heaviest are:
- D-1-11: a Java stack trace in the `POST /offices` 400 body, `routes/Offices.kt:45`;
- D-1-14: authorisation gaps on attendance reads and guest counts, decided `keep` at gate 1 (Q-1-09);
- D-1-21: deleting a user rewrites past reports, `UsersService.kt:107-115`;
- D-1-19 and D-1-09: recurring rules outlive their office or menu, or stall, `RecurrentSchedulesService.kt:41-42`;
- D-1-13: multi-step writes without a transaction.

## Options
| Option | You gain | You pay |
|---|---|---|
| Keep all 21, fix after go-live (default) | Parity provable on every golden case. One variable at a time. `known-defects.md` becomes the first release after go-live | The new system knowingly reproduces data-loss and authorisation traps until then |
| Fix selected defects before go-live as signed exceptions (D-1-21, D-1-19/D-1-09, D-1-14) | Fewer known traps at go-live | Parity differs on purpose for those cases. Each needs a new expected output and a signed exception. Behaviour change and migration in the same step |

## Decision
The signed parity table stands unchanged. **Keep all 21 defects.** Nothing is fixed before go-live, and the documented-exceptions table of `known-defects.md` stays empty.

For D-1-11, the signed mask compares only the status code and the presence of a body. The new system may return a plain error message instead of a stack trace, and this is not counted as a fix.

## Consequences
- Every unit reproduces the defects in its area exactly as the golden data shows: D-1-07 merged report blocks, D-1-09 strict `>` lower bound, D-1-12 partial-update resets, D-1-14 missing checks, D-1-19, D-1-20, D-1-21, and the others.
- A defect found in step 3 is logged in `known-defects.md` and kept, never fixed in the unit.
- Comparisons follow `parity.md` exactly. A new mask is its own `shared/mask-...` pull request, signed by the decider.

## Instruction for task briefs
Reproduce the legacy behaviour, defects included (see `known-defects.md` for your area). Compare against `golden/` with only the masks in `parity.md`. Never fix a defect inside a unit.
