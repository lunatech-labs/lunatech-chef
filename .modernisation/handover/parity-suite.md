# How to run the parity suite

The parity suite is the proof that the Rust service answers like the legacy did. It is an ordinary Rust test run: no special tool.

## Run everything (what CI runs)

```
cd chef-rs
DATABASE_URL=postgres://postgres@localhost:5432/postgres ./verify.sh
```

- Needs **Docker or any PostgreSQL** that the tests may create databases on (`CREATEDB`); each test creates its own database and drops it (`#[sqlx::test]`), so runs are independent. Use **one PostgreSQL per session**: the cleanup of one run can drop another run's test databases.
- The toolchain is pinned in `chef-rs/rust-toolchain.toml` (Rust 1.100.1): run it from `chef-rs/` so that `rustup` picks it (from another folder use `cargo +1.100.1`).
- `verify.sh` runs: `cargo fmt --check`, `clippy -D warnings`, every workspace test (`--test-threads=4`), the crypto-provider check on `cargo tree` (no `ring`, `openssl`, `native-tls`), and a release build without dev-dependencies. **`verify: OK` on the last line is the pass.**

## Run the whole golden scenario only

```
cd chef-rs
DATABASE_URL=… cargo test -p chef --test full_replay -- --nocapture
```

It replays the 202 steps in order through the real application against a fresh database, with the harness's doubles for Keycloak, the SMTP server and the signed Slack callbacks (nothing leaves localhost), and prints `191 matched, 9 masked, 2 accepted differences, 0 differs, …`. Every step runs on 2026-12-15 (`02-build.md`, "Test plan": why).

## Run one unit's steps

Each unit has its own replay (`chef-rs/crates/chef/tests/*_replay.rs`: `offices_replay`, `catalogue_replay`, `users_replay`, `schedules_replay`, `attendances_replay`, `reports_replay`, `monthly_report_replay`, `slack_replay`, `golden_replay` for the platform steps) and its own tests (`tests/<unit>.rs`). Example: `cargo test -p chef --test attendances_replay`.

## What the data is

- `.modernisation/golden/<interface>/inputs` and `expected`: one JSON file per step, **captured from the legacy** on 2026-12-14 against the baseline commit `aa5c15a` by `golden/capture/run-legacy.sh` (a local, isolated stack: never production).
- `chef-rs/crates/parity/manifest.json`: the owner unit, the masks, the bind rules and the triggers of every step.
- `parity.md`: the signed comparison rules. **A mask or an accepted difference is added only by a decider-signed change to `parity.md`**, never to make a test pass.

## The JVM oracles

Where a Java library's behaviour could not be read from the code, a JShell script runs the **legacy's own code** and its answers are kept next to it: `chef-rs/crates/chef/tests/fixtures/jvm/oracle-*.jsh` and `jvm-oracle-*.json`. The command to regenerate each is in its header (it needs JDK 25 and the built legacy, `golden/capture/run-legacy.sh`). The Rust tests read the JSON; they do not need a JVM.

## Capturing the legacy again

Only if the legacy changes (it should not): `golden/capture/run-legacy.sh` (fixed local ports: one run at a time, on a separate machine from other runs). Never against production.
