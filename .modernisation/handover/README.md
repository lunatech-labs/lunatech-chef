# Handover pack: Lunatech Chef, Kotlin to Rust

Prepared 2026-12-17 (step 4, part "handover"). **Draft until the client-side owner accepts it** (the human checkpoint of step 4): the acceptance is recorded at the end of this file.

The pack points to the files of the repository instead of copying them, so that it cannot drift: the repository is the source. Read in this order. **The pack is spread over the branches of step 4 until they are merged** (`shared/step4-start`, `switch/data`, `switch/switch`, `switch/rollback`, `switch/harden`, `switch/go-no-go`, `switch/handover`): some of the paths below exist only after all of them are on `modernisation`.

| # | What | Where |
|---|---|---|
| 1 | **The one-page final report** (scope, parity result, defects, risks left open) | `handover/final-report.md` |
| 2 | What the system does (context layer 1: overview, users, glossary, census) | `context/01-system.md`, `inventory.md`, `modules/`, `rules.md` |
| 3 | How it is built (context layer 2: layers, layout, standards, decoding, jobs and integrations, test plan, gold example) | `context/02-build.md` |
| 4 | The decisions | `context/decisions/ADR-001` (parity and bugs) to `ADR-004` (safety net), with ADR-002's amendments 1 to 3 |
| 5 | What must be the same, what may differ | `parity.md` (signed 2026-12-14, amended by the decider: the accepted differences and masks) |
| 6 | The golden data and how it was captured | `golden/` (`golden/README.md`, `golden/capture/`) |
| 7 | **How to run the parity suite** | `handover/parity-suite.md` |
| 8 | **The runbook**: the order of the day, the go/no-go checklist, the switch, the rollback, the smoke tests | `runbook.md`, `runbook/switch.md`, `runbook/rollback.md`, `smoke/` |
| 9 | Hardening | `hardening.md` |
| 10 | **Day 2**: monitoring, common failures, who to ask | `handover/day-2.md` |
| 11 | **The improvement release**: the kept defects and the improvement backlog, typed and ordered | `handover/improvement-release.md` (from `known-defects.md` and `improvement-backlog.md`) |
| 12 | Training outline for the client team | `handover/training-outline.md` |
| 13 | The risks | `risks.md` |
| 14 | The gate reports (what was accepted, with which gaps) | `gates/gate-1.md`, `gate-2.md`, `gate-3.md` |
| 15 | The unit files (brief, report, review of each of the 18 units) | `briefs/` |
| 16 | Open questions | `questions.md` (Q-1-05 and Q-1-11 still open) |
| 17 | The retrospective on the method and the project | `retro.md` (**a draft: the team corrects it**) |

## The code

- The Rust service: `chef-rs/` (a Cargo workspace: `crates/chef` is the service, `crates/parity` the test harness). The legacy is untouched at the baseline commit `aa5c15a4` (the only additions outside `chef-rs/`, `.modernisation/` and `.claude/` are the CI workflow and the Modernisation pointer in `CLAUDE.md`).
- **One command runs everything the CI runs:** `DATABASE_URL=postgres://… chef-rs/verify.sh` (formatting, lints as errors, every test, the crypto-provider check, the release build without dev-dependencies). CI runs the same on every pull request to `modernisation` (`.github/workflows/chef-rs.yml`).
- Packaging: `chef-rs/Dockerfile` (a Docker application on Clever Cloud; `runbook/switch.md`).

## Acceptance of the handover pack

- **Accepted by (client-side owner):** ________ **on:** ________ (empty until stated in chat)
