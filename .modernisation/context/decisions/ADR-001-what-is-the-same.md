# ADR-001: What is "the same"

- **Status:** accepted
- **Decided by:** Tanguy Serrand (tech lead and app owner), in the Claude Code session
- **Date:** 2026-12-03

## Context
The parity table (`parity.md`) was signed three times in step 1, the last on 2026-12-03 (gate 1). Nothing has changed since. The target stack changes from Kotlin/Ktor to Rust (ADR-002). Because of that, the 2026-11-26 rule that error texts must match literally was due for reconsideration: at least 4 golden cases expect raw JVM framework texts:
- A-23 `create-missing-field`: a serialised Jackson exception body with Kotlin class names;
- A-07 `bad-fromdate`: a java.time parse message;
- A-14 `create-duplicate-email`: a PostgreSQL error with its detail line;
- A-38 `create-bad-date`: the Ktor "Failed to convert request body to class com.lunatech.chef.api.domain.NewSchedule".

`known-defects.md` lists 29 bugs (D-01..D-29), all kept so far. The worst are:
- D-01: deleted users keep their access;
- D-04: any user can change the guest count;
- D-05: recurring lunches silently stop;
- D-08: the report under-counts guests.

## Options
| Option | You gain | You pay |
|---|---|---|
| Parity as signed, error texts literal | One rule for every case; clients that parse error bodies keep working | Rust reproduces JVM texts byte for byte, including the Jackson JSON body (a table of message templates) |
| Status only for framework-generated error bodies | Less work in Rust | `parity.md` changes and is signed again; error bodies no longer protected |
| Keep all 29 bugs | Clean, provable parity; one variable at a time | Known bugs live until after go-live |
| Fix D-04 and/or D-01 before go-live | Security issues closed earlier | Signed exceptions; parity cases change; behaviour and migration in the same step |

## Decision
- `parity.md` stands as signed on 2026-12-03, error texts included: **literal** (confirmed for the Rust target).
- **One exception, decided after the step 2 review (same day):** A-23 `create-missing-field`. Its body is the serialised Jackson exception of POST `/offices` (D-21): 76 KB with 3 JVM stack traces (212 frames with Ktor, Netty and Jackson line numbers, and the JDK version). That case compares **status and `Content-Type` only, and the body must be valid JSON**. `parity.md` was changed accordingly and must be signed again. The real fix, a clean message without a stack trace, is IB-29, after go-live.
- **Keep all 29 known defects.** There are no exceptions; fixes come after go-live from `improvement-backlog.md` (IB-19, IB-20, IB-23..IB-28).

## Consequences
- Every unit reproduces the legacy behaviour, bugs included, and its parity tests prove it on the golden datasets.
- Error texts vary with the input: java.time messages, PgJDBC messages (built from the server's fields), "Failed to convert request body to class ..." with the right class and package. Rust reproduces the rule that builds them, not one sample. Probe cases (U-00) pin down the variants that matter.
- Framework error texts are part of the contract. When the Rust code cannot produce them naturally, it builds them from templates taken from the golden files (Kotlin class names, Jackson field order, `REDACTED` source, `byteOffset`/`columnNr`).
- A difference found while building is either a bug in the new code or a new legacy bug. A new legacy bug goes to `known-defects.md` and is reproduced. Nothing is fixed without a signed exception.

## Instruction for task briefs
Reproduce the legacy exactly, known defects and error texts included, as `parity.md` says. Never fix a legacy bug: log it in `known-defects.md` and reproduce it.
