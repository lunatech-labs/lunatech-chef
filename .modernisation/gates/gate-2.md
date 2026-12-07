# Gate 2 review: Decide

- **Date prepared:** 2026-12-04
- **Prepared by:** Claude (evidence only), with an independent check by the `modernise-reviewer` agent. Claude does not sign gates.
- **Evidence state:** HEAD `b0fc67c` on `modernisation-trial`.

## Exit criteria

| # | Criterion | Result | Evidence |
|---|---|---|---|
| 1 | Four decision records accepted, each with a named human decider | pass, with caveat | ADR-001..004 accepted, decided by Tanguy Serrand (tech lead and app owner). The decisions were given in the Claude Code session; no `records/` entry for the step 2 session |
| 2 | Both target agents specialised and confirmed by the tech lead | pass, with caveat | Profiles filled in and confirmed by Tanguy Serrand. Recorded as of 2026-12-03 at their request; the confirmation was given on 2026-12-04 (`STATE.md` log) |
| 3 | Delivery backlog with a pilot unit, estimates marked for delivery to confirm | pass, with caveat | `backlog.md`: U-00..U-12, pilot U-01, 48-79 person-days marked for delivery to confirm. Q-9 open, delivery lead not named |
| 4 | Context pack layer 2 written | pass | `context/02-build.md` (gold example to fill after U-01) |
| 5 | Spec uplift choice recorded | pass | ADR-002: not worth it, same shape |
| 6 | Owner of go/no-go named | pass | ADR-004: Tanguy Serrand; go/no-go criteria proposed, to confirm at gate 4 |

Legacy untouched since baseline `098abd8`: yes. `guard.json` adds only `rust`. 35/35 citations checked correct. No secrets or local paths in the committed tree.

## Findings from the independent review

| # | Severity | Finding | Evidence |
|---|---|---|---|
| I-1 | important | ADR-002 (release binary always on the real clock) contradicts ADR-003 (nightly replay at the legacy's firing times): a replay after midnight sees another "today" than the live request. No decision on how the shadow gets a replay-time clock | ADR-002 "Clock"; ADR-003 Decision 1-2; `LocalDate.now()` e.g. `OfficesService.kt:69`, `UsersService.kt:154` |
| I-2 | important | No plan for authentication and Slack signatures during the replay: captured tokens expire, the Rust backend checks the JWKS signature, issuer and audience (`Application.kt:207-209`), and Slack HMAC has a 300 s window (`SlackInteraction.kt:25`) | ADR-003; U-12 |
| I-3 | important | No owner for: production request capture (place, retention), production access and config (Q-6, RK-02), a staging environment for the rollback rehearsal (not in the backlog), the delivery lead for Q-9 | ADR-003, ADR-004, `STATE.md` |
| I-4 | important | The point of no return cannot be met as written: 4 weeks almost never contain 2 runs of the 1st-of-month report (B-02); "8 Monday jobs" and B-03's Tuesday runs are unclear (Claude's wording, accepted by Tanguy Serrand) | ADR-004; `application.conf:55,70` |
| I-5 | important | Benoit and Nicolas are named as co-deciders of the point of no return, with no surname, no role beyond "sponsor side" and no record of their agreement. Tanguy Serrand holds every role (tech lead, app owner, decider of all ADRs, parity signatory, go/no-go owner); the skill gives gate 2 to the client sponsor (RK-04, RK-09) | ADR-004; `parity.md` sign-off |
| I-6 | important | `risks.md` not updated in step 2: no risks for production personal data in the capture, JVM error texts in Rust, double-run tooling, Q-8, I-1, I-2 | `risks.md` unchanged since step 1 |
| m-1 | minor | Q-8 (Flyway and unknown migrations) open, not planned in a unit | ADR-004 rule 1 |
| m-2 | minor | ADR-003 says the legacy becomes a "stubbed shadow" after cut-over, but its own Consequences say its Slack can only be switched off | ADR-003 |
| m-3 | minor | ADR-002 crate list misses crates the confirmed profile approves (chrono, uuid, tracing, tracing-subscriber) and edition 2024 | ADR-002; stack profile |
| m-4 | minor | `02-build.md` layout says services work "over a sqlx pool"; the ownership section says "executor" | `context/02-build.md` |
| m-5 | minor | ADR-002 sends frontend modernisation to the improvement backlog, but no IB item exists | `improvement-backlog.md` |
| m-6 | minor | Crate behaviour stated as fact before any version is pinned; to check when U-01 pins `Cargo.lock` (already required by the profile) | stack profile |
| m-7 | minor | `dashboard.md` stale (2026-12-01) | `dashboard.md` |
| m-8 | minor | IB rows sit after a paragraph in `improvement-backlog.md`, so they do not render as a table (since step 1) | `improvement-backlog.md:5-13` |

Not checked by the reviewer: the 36 screenshots for personal data; whether the step 2 decisions really came from Tanguy Serrand (no transcript in the repo); crate behaviour (nothing pinned, no network); Flyway behaviour (Q-8); production and Clever Cloud; the parity suite (not built yet).

## Gaps and risks

- No criterion fails. The plan for step 3 is sound up to U-11. The double run (U-12) and the rollback rehearsal rest on items nobody owns yet (I-3) and two design gaps (I-1, I-2).
- I-4 is an error in an accepted decision and needs a new wording from the owner.
- Decision power sits with one person; the client sponsor has not signed anything in the repo (I-5).

## Decision

- **Options offered:** continue / adjust / stop
- **Chosen by:** Tanguy Serrand (tech lead and app owner, signing for both sides), in the Claude Code session: **continue**. Gate 2 signed.
- **Date:** 2026-12-04
- **Accepted:** I-5, a single decider for every role, and no signature from the client sponsor in the repository (recorded as RK-14).
- **Conditions or adjustments:**
  1. Done at the gate:
     - I-4: point of no return reworded by Tanguy Serrand: the later of 4 weeks after the cut-over and one successful monthly report run (B-02), with all B-01 and B-03 runs in that period clean and no open parity difference.
     - I-5: the sponsor-side names were removed from ADR-004.
     - I-6: risks RK-10..RK-14 added.
     - Minor findings m-2..m-5 and m-8 fixed.
  2. **Before U-12 (double run) starts:** decide I-1 (replay clock) and I-2 (replay authentication and Slack signatures) in ADR-003, and name the owners of I-3: production request capture, production access and config (Q-6), staging for the rollback rehearsal. The delivery lead confirms the estimate (Q-9).
  3. Step 3 starts with U-00 (parity harness and probe cases), then the pilot U-01.
