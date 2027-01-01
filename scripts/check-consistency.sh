#!/usr/bin/env bash
# Builds the fixture tool component, then checks manifest <-> metadata()
# consistency against the built wasm (epic #285 TW9, sub-issue #296): the
# integration name (`fixture`) == metadata().slug == the bridge path
# segment, and every manifest tool equals its metadata() tool in name,
# description, input_schema, output_schema and credential_slot, with slots
# that exist. Exits non-zero naming every drift.
#
#   scripts/check-consistency.sh
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo=${CARGO_CMD:-cargo}

"$root/scripts/build.sh" >/dev/null
"$cargo" run --locked -q -p check-consistency -- "$root/dist/fixture.wasm" "$root"
