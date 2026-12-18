# Retrospective on the method and the project

**DRAFT written by Claude from the gate reports, the unit reports and the session; not final.** The kit asks that the team corrects it and adds what the data cannot show. It is not presented as final until Matheo Brise says so. Copy to `handover/` only if the client agrees; it also goes to Lunatech to improve the kit.

## What the numbers say

- **Coverage:** 202 golden steps from 20 interface folders plus CORS and DECODE; **202 of 202 pass** (191 identical, 9 under signed masks, 2 accepted differences). 20 of 45 inventory interfaces have a dataset of their own (accepted at gate 1); the others are covered indirectly or by JVM oracles.
- **Units:** 18 units accepted by their owner, 0 by anyone else; every one reviewed by the agents (the reviewer agent on all, the stack and architect agents where the process asks). 21 defects kept, 0 added in step 3. 453 tests passed (1 ignored) on the hardening branch.
- **Findings the reviews turned up** (examples recorded in the unit reports): a vacuous test that stayed green when `DISTINCT` was removed; eight wrong citations in doc comments (U-06); stale statements of the context pack (gate 3). **A security fix (`lettre`: 5 advisories) was found only by `cargo audit` in step 4**, not by any review: a dependency scan belongs at the start of step 3.
- **Estimate against actual:** 25 to 42 days estimated for step 3 (for delivery to confirm; no delivery lead); **4 calendar days actual** (2026-12-14 to 2026-12-17, 230 commits), one person with Claude. Not comparable: the estimate assumed a team.
- **Size:** 4,560 lines of Kotlin became about 10,100 lines of Rust service code, 12,200 lines of tests and a test harness; the tests outweigh the service.

## What worked

- **Parity first, seen failing:** writing the replay of a unit's golden steps before the code and watching it fail for the right reason made every unit start from a proof.
- **Running the legacy's own code (JVM oracles)** instead of reading a library's behaviour: Quartz's fire times in daylight saving, POI's workbook, simple-java-mail's recipient grammar, Jackson's decoders, Ktor's form parser. It repeatedly corrected a confident reading of the code.
- **Break-it:** a deliberate change per rule path found tests that checked little (survivors) in almost every unit.
- **Independent agent review** found real things (a mailer that could stop the whole service from starting, a form encoding that differed from Ktor's, a second copy of a lookup, a `Debug` that could print secrets) that the author's tests did not.
- **One verify command, the same in CI**, and an architecture test that makes the layer rules fail the build.
- The guard that protects the legacy: no legacy source file changed since the baseline; the only additions outside `chef-rs/`, `.modernisation/` and `.claude/` are the CI workflow and four lines of `CLAUDE.md` (gate 3, criterion 1).

## What did not work, or cost more than expected

- **Unit size:** U-04 was kept at size L by choice; U-09 came out near L against an M estimate (three parts: a signed callback, a job with a client, a fake server). The units that were split early (U-00) went better.
- **Decisions that came late:** the replay day for the DECODE steps (decided at the very end), packaging and deployment (left to step 4), the questions Q-1-05 and Q-1-11 about production (still open): all of them are facts that only the operator holds.
- **The context pack drifted** between gate 2 and gate 3 (an "axum fake", `tokio-cron-scheduler`, `serde_urlencoded`, "local cargo is 1.88"); gate 3 had to repair it. A rule "a unit that contradicts the pack amends it in the same pull request" would have avoided it.
- **Shared files edited inside unit branches** (Cargo manifests, `main.rs`): each time reported, each time decided in chat by the same person; the rule is about a second person looking, and there was none.
- **The CI was written and never run** until the gate asked: a pull request was never opened, because work went in by fast-forward.
- **Review of the reviewers:** a mutation run by the reviewer agent was once mis-anchored and reported a survivor that was not; an agent once reported a requirement that the code did not have. Both were caught by running the thing.

## Where the AI misled us

- **Confident readings later corrected by running the legacy:** "a missing `ok` in a Slack answer is an exception" (it is `false`); "an invalid Boolean in a request body is a 400" (the decoders default it); "query names are case-sensitive" (they are not); the expected statuses of the smoke script (a normal user gets 403 on `GET /users`, not 200: caught by checking the golden).
- **Choosing a dependency version for its age** instead of its patch state: `lettre` 0.11.24 (30 days old) was picked at U-08 while 0.11.26, the patched one, had been out since 2026-12-09; the dependency scan only came at step 4.
- **Tests that passed but checked little:** the `DISTINCT` test, the control-character test that only asserted a cell existed, a "violates nothing" mutation that never applied because a formatter had re-wrapped the text.
- **Stale statements in documents** that the code had overtaken (listed at gate 3).
- Caught only by a human: the choice to put everything on one person is a limit the agents cannot lift; they cannot say "nobody but you has read this".

## Changes proposed to the kit, the framework or the training

- `modernise-build`: a step that **runs the CI once on a pull request before the first unit** (it should not be found at gate 3).
- `modernise-build`: **"update the context pack in the same branch when the code contradicts it"** as an operating rule; and a check of the pack's statements against `Cargo.toml` at each gate.
- `modernise-build`: the **JVM oracle** as a named technique with a template (`oracle-*.jsh`, the command in the header, the JSON next to it), for every unit that ports a library's behaviour.
- `modernise-build`: a note that **a dependency chosen for its age must also be checked with the advisory database** (`cargo audit`), and that the scan belongs at the start of step 3, not step 4.
- `modernise-switch`: the data part should say plainly that **"same model, shared database" skips the migration and adds read/write constraints and read-only checks**: this run wrote them from scratch.
- `modernise-gate`: the criterion "accepted by a human who is not its owner" will fail in every solo run: say so once in the template and ask for the acceptance of the gap rather than re-deriving it each time.
- `modernise` (team): a **named second person** for the accepted-by-author gap, even for an hour per unit (a read of the report and one test run).

## Working as a team

- **Solo run.** One person held every seat: lead, owner of all 18 units, decider, business expert and operations (RK-1-08). No review waited, no two people needed the same file, no decision waited for another person: and no decision was challenged by one. The agents played reviewer; they never played the person who says no.
- The lanes, the review ring and the fast-forward merges were mostly ceremony in a one-person team; the branch discipline (one branch per unit, the user pushes and merges) was still useful: it gave a history per unit and a CI trigger.
- Where the same person held two seats: the gate 1 parity table (drafted and signed by the same person), the ADRs, each unit's acceptance, the masks, the accepted gaps. The gate reports list them, the signature accepts them.

## To add (the team, not Claude)

What the data cannot show: what the business thought of the demos (there were none), what the first week in production teaches, which of these notes the team disagrees with.
