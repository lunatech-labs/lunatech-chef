# Runbook and go/no-go (step 4)

Kept by the lead. It links the parts of step 4 and holds the go/no-go checklist of ADR-004. **Nothing here has been run on Clever Cloud or in staging: every box below that says "rehearsed" is empty on purpose.** The owner of the green light is **Matheo Brise** (ADR-004), who is also the person who rehearses and runs the go-live: there is no second person (solo run).

## The parts

| Part | File | State (2026-12-17) |
|---|---|---|
| Data | `data-migration.md` | not applicable (same model, shared database); constraints and the read-only checks `smoke/db-sanity.sql` |
| Switch (big bang, ADR-003) | `runbook/switch.md`, `smoke/smoke.sh`, `chef-rs/Dockerfile` | written, **not rehearsed**; the image builds and runs locally (the preparers' run, output not kept) |
| Rollback (ADR-004) | `runbook/rollback.md` | written, **not rehearsed**, **no timing measured** |
| Hardening | `hardening.md` | done: 0 vulnerabilities, 0 routes weaker, 2 fixes; F-4 awaits a decision |
| Handover | `handover/`, `retro.md` | in preparation |

## The order of the day

`runbook/switch.md`, section C (thirteen steps, each with its check), then, **if a check fails or the owner of the green light decides**, `runbook/rollback.md`, section 2 (nine steps). The times of the day are written here by the person who owns the go-live when the day is chosen:

| Item | Value |
|---|---|
| Day chosen (the 2nd to the 5th of a month, after the report mail of the month; never Monday or Tuesday morning around 10:00) | ________ |
| Freeze starts / legacy stopped | ________ |
| Rust application started | ________ |
| Domain moved | ________ |
| Smoke finished | ________ |
| Decision (stay or roll back) | ________ |
| Legacy production commit (rollback target) | ________ |
| Rust image commit (the commit CI passed) | ________ |
| Snapshot id | ________ |
| Support, first days: who reads the logs, the mailbox and the Slack messages the morning after the first jobs | ________ |

## Go/no-go checklist (ADR-004 criteria, and the conditions of gates 2 and 3)

Tick a box only with the evidence written next to it. A box that cannot be ticked is a **no-go** unless the owner of the green light accepts it in writing here, with the reason.

| # | Criterion | State | Evidence or what is missing |
|---|---|---|---|
| 1 | **100 percent pass on the golden datasets** (ADR-004) | ◐ | ticked for `8d6cb63`: `full_replay.rs` 202 of 202 (191 matched, 9 masked, 2 accepted differences), `chef-rs verify` green on pull request #982. **Not ticked for the code that will be deployed** (it includes the `lettre` bump and the redacted `Debug` of `switch/harden`): green CI on the exact commit, on the day |
| 2 | **Production job flags known and set the same on the new application** (Q-1-05, ADR-003) | ☐ | **open**: which jobs are enabled in production, the crons, `EMAIL_RECIPIENTS`. Read them from the legacy application's environment and write them here (names and non-secret values only). Also needed to confirm the cut-over window |
| 3 | The Slack token and scopes known; the workspace's size known (Q-1-11, D-1-15) | ☐ | **open** |
| 4 | Keycloak key supported (Q-1-14) | ☑ | RS256, RSA 2048 bits, **as reported by Matheo Brise** (read from the realm's JWKS), 2026-12-17: not a run of ours |
| 5 | **Rollback rehearsed and timed in staging** (ADR-004) | ☐ | `runbook/rollback.md` sections 2 and 3: the durations are blank |
| 6 | **Runbook rehearsed in staging** (`runbook/switch.md` A to C, the smoke script with tokens, the domain move) | ☐ | not done; see "What must be rehearsed" |
| 7 | **Hardening checklist closed or accepted** (ADR-004) | ◐ | `hardening.md`: done; **F-4** (JWKS timeout) needs the decider's yes or no (a behaviour change in a failure case: a documented exception, or after go-live); the performance baseline item is not measured |
| 8 | **Backup taken, restore timed** | ☐ | the add-on's backup is made on the day; the restore is timed in staging |
| 9 | The mail's TLS path run once (gate 3 condition) | ☐ | send the monthly mail from staging to a mailbox of yours, over the real relay |
| 10 | The CA bundle of the image checked (Slack and the relay are reached over TLS) | ☐ | the image installs `ca-certificates`; confirm with the staging mail and a Slack call |
| 11 | The report mail of the month sent, the day is not Monday or Tuesday morning | ☐ | on the day |
| 12 | The legacy application's last production commit recorded, its environment untouched, it can be started again | ☐ | `runbook/switch.md` A5 |
| 13 | Support for the first days named | ☐ | the table above |
| 14 | The users told | ☐ | |
| 15 | The authenticated half of the smoke script passes in staging, 0 skipped | ☐ | needs an admin and a normal token |

**Owner of the green light:** Matheo Brise. **Green light given:** ☐ yes ☐ no, on ________ at ________ (not filled by the preparers).

## What must be rehearsed in staging (the human checkpoint)

Claude cannot do these and never marks them done. The person who rehearses reports the outcome in chat, and it is written here as reported:

1. **`runbook/switch.md` A to C, in full**, on a staging application of the same kind, with a **copy** of production data: the image builds on Clever Cloud (and how long it takes), the container starts, the three `REACT_APP_*` build arguments reach the frontend, the domain move works as written (or not: write the real commands), the thirteen steps run in order.
2. **`smoke/smoke.sh` with an admin and a normal token**: 0 failed, 0 skipped.
3. **`runbook/rollback.md` section 2**, timed; and **section 3** (the snapshot's restore), timed.
4. **The mail over the real relay** and **Slack over the real API** from staging (one monthly mail, one reminder to yourself).
5. The application by hand, as an admin and as a normal user, on the staging copy.

**Rehearsal reported by:** ________ **on:** ________ **outcome:** ________ (empty until reported)

## After the go-live

`runbook/switch.md` section D. The first improvement release is `improvement-backlog.md` and the kept defects (`known-defects.md`), starting with the security-relevant ones (`hardening.md` F-18, `IMP-1-21` to `IMP-1-28`).
