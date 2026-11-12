#!/bin/sh
# The checks every workspace member must pass. tools/hooks/pre-commit runs it; run it by hand any time.
set -e
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --quiet
# The packed form's stub is a workspace of its own (bootstrap/Cargo.toml says why).
cargo fmt --check --manifest-path bootstrap/Cargo.toml
cargo clippy --manifest-path bootstrap/Cargo.toml --target-dir target/bootstrap --all-targets -- -D warnings
cargo test --manifest-path bootstrap/Cargo.toml --target-dir target/bootstrap --quiet
