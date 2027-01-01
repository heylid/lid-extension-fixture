#!/usr/bin/env bash
# Checks that wit/tool-component-0.1.0/ is identical to lid-extensions'
# copy on its epic branch: lid-extensions owns the interface and this
# repository vendors it unchanged (see wit/README.md).
#
#   scripts/check-wit.sh [ref]    # default: epic-285-wasmtools
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
ref=${1:-epic-285-wasmtools}
repo=heylid/lid-extensions
file=wit/tool-component-0.1.0/tool-component-0.1.0.wit

remote=$(mktemp)
trap 'rm -f "$remote"' EXIT
gh api -H "Accept: application/vnd.github.raw" "repos/$repo/contents/$file?ref=$ref" >"$remote"
if ! diff -u "$remote" "$root/$file"; then
  echo "error: $file differs from $repo@$ref; copy it again (and update wit/README.md)" >&2
  exit 1
fi
echo "$file is identical to $repo@$ref"
