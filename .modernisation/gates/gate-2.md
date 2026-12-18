# Gate 2 review: Decide

- **Date prepared:** 2026-12-14
- **Prepared by:** Claude with the lead (evidence only). Claude does not sign gates.
- **Evidence branch:** `shared/gate-2` at `caf301d`. It is the base branch `modernisation` at `7cdac85`, with step 2 merged (by fast-forward, locally, by the lead; `origin/modernisation` is still at gate 1), plus:
  - `fb900e1`: fixes from the agent check;
  - `shared/parity-gate2` (`8d1f1b0`): three parity amendments signed by the decider at this gate;
  - `caf301d`: the build guide aligned with them.
- **Independent check:** the `modernise-reviewer` agent, 2026-12-14. Verdict "send back": one criterion fails as written, and two places contradicted the signed `parity.md`. Both contradictions were settled by the decider at this gate. The minor findings were fixed (list below).
- **Solo run: the work had no independent human review.**

## Exit criteria

| # | Criterion | Result | Evidence |
|---|---|---|---|
| 1 | Four decision records accepted, each with a named human decider | pass (caveat) | ADR-001..ADR-004 are `accepted`, each "Decided by: Matheo Brise, client decider (stated in chat)". ADR-002 amendment 1 the same. Caveat: the decider is also the lead (RK-1-08) |
| 2 | Backlog with a pilot unit, waves, an owner and a **different** reviewer for every unit, and estimates marked for delivery to confirm | **fail as written** | Pilot U-01 (offices). 6 waves, consistent with the dependencies. Every unit has an owner (Matheo Brise). Estimates of 24-40 person-days are labelled "for delivery to confirm". **But every reviewer cell says "agent only (solo, gap)"**: no unit has a different human reviewer (RK-2-02) |
| 3 | Every in-scope inventory item covered by a unit | pass | `backlog.md` Coverage: all 45 items in exactly one unit, checked by the agent's script. B-04 is retired and replaced by a V12 startup check (ADR-002 amendment 1) |
| 4 | Both target agents specialised and confirmed by the lead | pass | `.claude/agents/modernise-target-architect.md` and `modernise-target-stack.md`: profiles filled, reviewed in review mode by both agents (findings applied), and "Confirmed by the lead, Matheo Brise, on 2026-12-14" |
| 5 | Context pack layer 2 written | pass | `context/02-build.md`: architecture and layers with an architecture test, layout, standards, decoding and errors, JSON, observability, test patterns, building in parallel, and a gold-example placeholder |
| 6 | Spec uplift choice recorded | pass | ADR-002: "not taken", decider, 2026-12-14, replaced by the targeted extra tests listed in `02-build.md` |
| 7 | Owner of go/no-go named | pass | ADR-004: "Owner of the green light: Matheo Brise" |

Also checked by the agent: **legacy untouched** (the diff from `aa5c15a` outside `.modernisation/`, `.claude/` and `CLAUDE.md` is empty); `guard.json` gained only `chef-rs` and `.github/workflows/chef-rs.yml`; **no invented crate** (every crate named is in ADR-002 or amendment 1); **14 of 14** citations match; every earlier finding from the target-architect and target-stack reviews is addressed.

## Independence

| Work | Owner | Reviewed by | Gap |
|---|---|---|---|
| ADR-001..004 and amendment 1 | Matheo Brise (lead, prepared) | Matheo Brise (decider, decided); target agents and reviewer agent | **Client seat and Lunatech seat held by the same person** |
| Parity amendments (JVM-parse mask and its scope, Database row, Emails method, accepted differences) | Matheo Brise (lead) | Matheo Brise (decider) | **Same person drafts and signs.** There is no proof-hat review (RK-1-06) |
| Backlog and assignment | Matheo Brise (lead) | Matheo Brise (lead, confirmed) | **Accepted by its own author** |
| Target-agent profiles | Claude (drafted) | target agents in review mode; Matheo Brise (lead, confirmed) | None by role. There is no second human |
| Every unit U-00..U-09 (step 3, planned) | Matheo Brise | agents only | **Owner will accept own units** (RK-2-02) |
| Gate 2 decision | Matheo Brise (decider) | none | **The decider is the lead who prepared the gate** |

## Gaps and risks

**Failing criterion. It needs an explicit decision to accept:**
1. **Criterion 2:** no unit has a human reviewer other than its owner. Mitigation: the reviewer agent and both target agents review every unit, and RK-2-02 asks for a second Lunatech engineer on U-00, U-07, U-08 and U-09.

**Process exceptions, recorded:**
- The "Accepted differences" table of `parity.md` (user cache, B-04) went in with the step 2 commit instead of its own `shared/` pull request. The mask was merged into `decide/session`, not into the base branch first. The decider's signature covers both (sign-off scope line, gate 2).
- The base branch moved by local fast-forward, not by a pull request; `origin/modernisation` is behind. The lead pushes.
- The estimates are written in the repository, which `TEAM.md` reserves for the delivery lead. No delivery lead is named.
- The target agents could not review a pilot brief, because `briefs/` is empty until step 3. **Condition:** run both agents on the U-01 brief before U-01 starts.

**Open points carried into step 3:**
- **Q-1-05 (partly open):** the production job flags, crons and `EMAIL_RECIPIENTS`. The cut-over window in ADR-003 assumes the default crons; **re-derive it once Q-1-05 is answered**. Q-1-02 and Q-1-11 are also still open.
- **Crate behaviours marked UNCONFIRMED** in the stack profile, checked in U-00: tokio-cron-scheduler time zone, `?` and day names; `#[sqlx::test(migrations = false)]`; jsonwebtoken leeway and crypto backend; lettre recipient parsing.

**Risks, new at this gate:**
- RK-2-01 (medium likelihood, high impact): rebuilding the JVM behaviours in Rust.
- RK-2-02 (high, medium): owners accept their own units.

Still open: RK-1-04, RK-1-06, RK-1-07, RK-1-08, RK-1-09.

**Fixed after the agent check (`fb900e1`, `caf301d`):**
- the lead-owned file list is the same in `02-build.md` and the architect profile;
- the packaging wording leaves the Clever Cloud app to step 4;
- one rule for `unwrap`;
- `KTOR_ENV` added to the stack profile;
- the Slack 401 trap covers every empty-body case;
- the place of the B-04 check (`main.rs`);
- the architecture test also covers `rust_xlsxwriter` and `tower-http`;
- one owner per golden step (098-100 → U-05);
- one home for `clevercloud/` (step 4) and `main.yml` (left unchanged);
- STATE.md updated (React 19; amendment 1 crates).

**Not checked by anyone:** the chat statements behind "stated in chat"; whether pull requests exist on GitHub; crate behaviour against its documentation (no network).

## Decision

- **Options offered:** continue / adjust / stop
- **Chosen:** continue. Gate 2 signed.
- **Chosen by:** Matheo Brise, as the client's decider and as the Lunatech lead (stated in chat)
- **Date:** 2026-12-14
- **Conditions:**
  - both target agents review the U-01 brief before U-01 starts;
  - the cut-over window of ADR-003 is re-derived once Q-1-05 (the production job flags and crons) is answered.
- **Accepted gaps (stated in chat by the decider):**
  - Criterion 2: no unit has a human reviewer other than its owner. Agents review every unit (RK-2-02).
  - The process exceptions listed above: parity changes not merged to the base branch by their own pull request first; the base branch moved by local fast-forward; estimates in the repository with no delivery lead named; no pilot brief reviewed yet.
  - Every independence gap in the table above.
