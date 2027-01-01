#!/usr/bin/env bash
# Builds the fixture tool component to dist/: dist/fixture.wasm (and, with a
# version argument, dist/fixture-<version>.wasm for a release) plus
# dist/SHA256SUMS. After heylid/lid-aws scripts/build.sh: a pinned toolchain
# (rust-toolchain.toml), Cargo.lock, no paths in the output (remapped), no
# debug info, one codegen unit; tools/componentize wraps the core module
# into a component with no WASI adapter.
#
#   scripts/build.sh [version]
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo=${CARGO_CMD:-cargo}
version=${1:-}
target_dir=${CARGO_TARGET_DIR:-$root/target}
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}

$cargo build --locked --release -p componentize

export RUSTFLAGS="--remap-path-prefix=$root=/lid-extension-fixture --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$rustup_home=/rustup"

mkdir -p dist
rm -f dist/*.wasm dist/SHA256SUMS
$cargo build --locked --release --target wasm32-unknown-unknown -p lid-fixture-tool
name=fixture${version:+-$version}
"$target_dir/release/componentize" "$target_dir/wasm32-unknown-unknown/release/fixture.wasm" "dist/$name.wasm"
(cd dist && sha256sum -- *.wasm > SHA256SUMS && cat SHA256SUMS)
