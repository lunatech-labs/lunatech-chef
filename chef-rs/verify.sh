#!/usr/bin/env bash
# The one verify command (02-build.md "Building in parallel"). CI runs exactly this.
# Needs only DATABASE_URL: a Postgres where the tests may create databases (CREATEDB).
# Use one Postgres per session or CI job: sqlx test cleanup may drop other runs' test databases.
set -euo pipefail
cd "$(dirname "$0")"
: "${DATABASE_URL:?set DATABASE_URL to a Postgres the tests may create databases on}"

cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
# At most 4 test threads: sqlx's #[sqlx::test] databases share one parent pool capped at 20
# connections; at 10 parallel tests (a 10-core laptop) runs stalled ~30 s on that pool.
cargo test --workspace --locked -- --test-threads=4
# The shipped binary without dev-dependencies (their sqlx features must not leak into it).
cargo build --locked -p chef --bin chef

# One crypto provider (ADR-002 amendment 2): no native-tls, openssl, ring, nor jsonwebtoken's
# rust_crypto backend (rsa, p256, p384, p521, ed25519-dalek) in what the service
# builds for this host, normal and dev dependencies included. A failing `cargo tree` fails verify.
tree="$(cargo tree -p chef -e normal,dev,build --locked --prefix none --no-dedupe)"
if grep -E '^(native-tls|openssl|openssl-sys|ring|rsa|p256|p384|p521|ed25519-dalek) v' <<<"$tree"; then
  echo "verify: a forbidden TLS/crypto crate is in the dependency tree" >&2
  exit 1
fi
grep -q '^aws-lc-rs v' <<<"$tree" || { echo "verify: aws-lc-rs missing from the dependency tree" >&2; exit 1; }
echo "verify: OK"
