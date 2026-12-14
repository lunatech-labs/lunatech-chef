# Modernisation state

Kept by the lead. It changes at init, at a step change and at a gate, and at no other time. Who is doing what is in the unit files and on the branches: `/modernise status` builds the board from them. Open questions are in `questions.md`.

- **Project:**
- **Kit version:** (from `.claude/skills/modernise/VERSION`)
- **Base branch:** (the branch pull requests target; nobody commits on it)
- **Legacy code path:**
- **Legacy stack:**
- **Can the legacy run locally:** yes / partly / no
- **Baseline commit:** (set by init: the commit the legacy tree is compared against)
- **Working tree clean at baseline:** yes / no
- **New code location:** (set in step 2, also added to `allowPaths` in `.modernisation/guard.json`)
- **Target stack:** (set in step 2)
- **Started:**

| Step | Status | Gate signed by | Date |
|---|---|---|---|
| 1. Understand | not started | | |
| 2. Decide | not started | | |
| 3. Build and prove | not started | | |
| 4. Switch | not started | | |

Status values: `not started`, `in progress`, `waiting for gate`, `gate signed`, `stopped`.

## Milestones

One line per step change or gate. The detail is in git, in the pull requests and in the gate reports.

- (date) workspace initialised
