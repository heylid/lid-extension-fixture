#!/bin/sh
# Builds the fixture credential-type wasm component, the same steps
# lid-credentials uses for its built-in test types
# (scripts/build-test-types.sh): a wasm32-unknown-unknown cdylib made a
# component with `wasm-tools component new`, then validated. Needs the pinned
# Rust toolchain (rust-toolchain.toml) with the wasm32-unknown-unknown target,
# and wasm-tools (1.264.0):
#   cargo install wasm-tools --version 1.264.0 --locked
set -eu
cd "$(dirname "$0")"
# Build locked when a lockfile is present, so the pin-time rebuild in Lid's
# build worker resolves exactly what you tested. Commit the generated
# Cargo.lock after the first build.
if [ -f Cargo.lock ]; then
  ${CARGO:-cargo} build --locked --release --target wasm32-unknown-unknown
else
  echo "note: no Cargo.lock yet; building unlocked. Commit the generated Cargo.lock so the pin-time rebuild resolves exactly what you tested (build.sh will then use --locked)." >&2
  ${CARGO:-cargo} build --release --target wasm32-unknown-unknown
fi
mkdir -p dist
wasm-tools component new target/wasm32-unknown-unknown/release/lid_fixture_token.wasm \
  -o dist/credential-type.wasm
wasm-tools validate --features component-model dist/credential-type.wasm
size=$(wc -c < dist/credential-type.wasm)
if [ "$size" -gt 8388608 ]; then
  echo "error: dist/credential-type.wasm is $size bytes; a credential type is at most 8388608 bytes (8 MiB)" >&2
  exit 1
fi
echo "built dist/credential-type.wasm ($size bytes)"
