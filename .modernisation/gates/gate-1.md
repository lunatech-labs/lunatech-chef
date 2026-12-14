# Gate 1 review: Understand

- **Date prepared:** 2026-12-14
- **Prepared by:** Claude with the lead (evidence only). Claude does not sign gates.
- **Evidence branch:** `shared/gate-1` at `f45e05a`, containing `understand/split` (c5f2e50..f45e05a). **Not merged into the base branch `modernisation` and not pushed.** The lead pushes and merges.
- **Independent check:** the `modernise-reviewer` agent, 2026-12-14. Verdict "send back": 2 of 8 criteria fail. Its fixable findings were corrected in `f45e05a` (listed below).
- **Solo run: the work had no independent human review.**

## Exit criteria

| # | Criterion | Result | Evidence |
|---|---|---|---|
| 1 | Inventory confirmed by a human; no in-scope item `UNCONFIRMED` | pass (caveat) | `inventory.md`: all 45 rows (12 screens, 19 APIs, 4 batches, 1 file, 5 integrations, 4 emails/reports) are `CONFIRMED` by Matheo Brise (business expert), 2026-12-14; none dead or out of scope. Caveat: the confirmer is also the lead (RK-1-08) |
| 2 | Every in-scope module documented | pass | `modules/M-1-01`..`M-1-06`. Every one of the 45 items maps to exactly one module (checked by script and by the agent) |
| 3 | Every lane reviewed by someone who is not its owner, and merged | **fail** | `TEAM.md`: lane 1 is "reviewed by nobody (solo)". It was reviewed only by the reviewer agent (two passes, findings fixed). `understand/split` is not merged into `modernisation` |
| 4 | Business rules reviewed by the business | pass (caveat) | `rules.md`: R-1-01..R-1-26, all `CONFIRMED` by Matheo Brise (business expert), 2026-12-14 (Q-1-06..Q-1-08). Caveat: the reviewer also wrote the rules |
| 5 | Golden datasets for every in-scope interface, or gaps accepted in writing | pass | `golden/`: 121 steps, 20 interface folders; 24 of the 28 API, batch, file and email items covered. Two complete captures gave identical files. Gaps accepted in writing by the decider on 2026-12-14: `S-screens`, `A-19`, `B-03` (with E-02 and I-02), `B-04`. Integrations I-01..I-05 are covered through the APIs |
| 6 | Parity table signed | pass | `parity.md`: signed by Matheo Brise, decider, 2026-12-14, "as is". Six mask rows, presented in chat as five (the two error-body masks were described together). No proof-hat review took place (RK-1-06) |
| 7 | Risk register present | pass | `risks.md`: RK-1-01..RK-1-09 and a cost-of-ownership note |
| 8 | Context pack layer 1 reviewed by the lead, a second team member and a client expert | **fail** | `context/01-system.md`: reviewed by Matheo Brise, who is the lead and the client expert. No second team member exists. The file was corrected after the agent check (stale seats, parity status, register ranges) and has not been re-read since |

Also checked: **legacy untouched** (`git diff aa5c15a --stat` outside `.modernisation/`, `.claude/` and `CLAUDE.md` is empty); **no duplicate IDs** (R 26, D 21, Q 13, IMP 11, RK 9); **14 of 14** sampled citations match the code.

## Independence

| Work | Owner | Reviewed by | Gap |
|---|---|---|---|
| Lane 1 (whole repository): inventory, modules, rules, defects, golden data | Matheo Brise | `modernise-reviewer` agent only | **Accepted by its own author.** No human reviewer |
| Inventory and rules confirmation | Matheo Brise (lead) | Matheo Brise (business expert) | **Client seat and Lunatech seat held by the same person** |
| Parity table | Matheo Brise (lead, proof hat) | Matheo Brise (decider) | **Same person drafts, checks and signs.** The proof hat is worn by the lead, which the method forbids |
| Context pack layer 1 | Matheo Brise | Matheo Brise | **No second team member** |
| Operations answers (time zone, locale, instances) | Matheo Brise (operations) | none | **Client seat and Lunatech seat held by the same person** |
| Gate 1 decision | Matheo Brise (decider) | none | **The decider is the lead who prepared the gate** |

## Gaps and risks

**Failing criteria. They need an explicit decision to accept:**
1. **Criterion 3:** no human review of the lane, and the lane is not merged. Mitigation so far: two agent reviews, all findings fixed. Merging needs the lead's own pull request click.
2. **Criterion 8:** the context pack was reviewed by one person in two seats, with no second team member.

**Open questions carried into step 2:**
- **Q-1-05 (partly answered):** which jobs are enabled in production, their crons, `EMAIL_RECIPIENTS`. Owner: operations (Matheo Brise). Effect: whether B-01, B-02 and B-03 must be live at the switch.
- **Q-1-02:** what cannot run locally. In practice everything ran locally except outbound Slack. Owner: operations.
- **Q-1-11:** Slack token type and workspace size (D-1-15). Owner: operations / Slack admin.

**Decisions taken without the person they were addressed to:** Q-1-03 was addressed to Tanguy Serrand and the decider. The decider closed it alone ("independent, replace the trial"), so RK-1-01 is closed.

**Open risks:** RK-1-04 (job flags unknown), RK-1-06 and RK-1-08 (no independence), RK-1-07 (defects kept on purpose, including data-loss and authorisation gaps), RK-1-09 (manual workarounds outside the system).

**Fixed after the agent check (`f45e05a`):** stale golden step citations in D-1-11, D-1-17 and the golden README; the context pack (seats, parity status, ranges); the parity sign-off mask count; the Q-1-03 and Q-1-10 answers; RK-1-03; new IMP-1-11 for a configurable Slack base URL.

**Not checked by anyone:** that the capture reproduces on another machine; that the statements naming Matheo Brise to the client seats were made (they are recorded by the person they name); remote state (nothing pushed).

## Decision

- **Options offered:** continue / adjust / stop
- **Chosen:** continue. Gate 1 signed.
- **Chosen by:** Matheo Brise, as the client's decider and as the Lunatech lead (stated in chat)
- **Date:** 2026-12-14
- **Conditions or adjustments:** the open questions Q-1-02, Q-1-05 (job flags, crons, recipients) and Q-1-11 are carried into step 2 with operations (Matheo Brise) as owner. `understand/split` and `shared/gate-1` are to be pushed and merged by the lead.
- **Accepted gaps (stated in chat by the decider):**
  - Criterion 3: no human review of lane 1, and the lane not yet merged at signature (solo run).
  - Criterion 8: context pack layer 1 reviewed by one person in two seats, with no second team member.
  - Every independence gap in the table above.
