# Delivery backlog

Kept by the lead. It says what the units are, in which order, and who owns and reviews each one. It does not say how far a unit is: that is in the unit's own file (`briefs/<unit>.md`), and `/modernise status` reads it from there. So this file changes when the plan changes, not when work moves.

| Unit | What | Interfaces | Golden data | Size | Risk | Depends on | Wave | Owner | Reviewer |
|---|---|---|---|---|---|---|---|---|---|
| U-00 | Skeleton and parity harness: one verify command, safe to run by several people at once, run by CI on every pull request | | all (harness) | | | none | 0 | lead | lane 2 |
| U-01 | **Pilot** (small, low risk, well covered): becomes the gold example | | | S | low | U-00 | 0 | whole team, lead at the keyboard | lane 2 |

**Waves.** Wave 0 is the harness and the pilot, built together. A unit is in wave N when everything it depends on is in an earlier wave. Units of the same wave can be built at the same time by different people. Nobody starts a unit before its dependencies are accepted on the base branch.

**Coverage.** Every in-scope inventory item and every legacy path belongs to exactly one unit. What several units need (time utilities, messages, filters, static assets, error pages) is a unit of its own, early: (list them)

**Splits.** A unit that turns out too big is split by the lead, here, on the base branch, before work goes on.

**Estimates.** Size S, M or L and a rough effort range per unit, with a total. They are estimates for delivery to confirm, not commitments. Nobody else quotes numbers.
