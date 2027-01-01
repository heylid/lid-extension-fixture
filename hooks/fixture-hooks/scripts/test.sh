#!/bin/sh
# Builds the component, runs its unit tests, then runs the engine tests
# (the real wasm through lid-extensions' HooksHost against a stub fake
# provider). Needs the pinned Rust toolchain (rust-toolchain.toml, with the
# wasm32-unknown-unknown target) and wasm-tools 1.264.0; the engine tests
# additionally fetch the pinned lid-extensions rev on first run.
set -eu
cd "$(dirname "$0")/.."
./build.sh
cargo test
cargo test --manifest-path engine-tests/Cargo.toml
