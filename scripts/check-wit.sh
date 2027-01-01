#!/usr/bin/env bash
# Checks the vendored WIT: (1) wit/tool-component-0.1.0/ matches the
# recorded sha256 pin below — this is what CI enforces, since CI has no
# credential for the (private) lid-extensions repository and cannot fetch
# it; (2) when gh can read lid-extensions, also byte-compare against the
# remote copy on the ref. Update the pin in the same PR that re-vendors.
#
#   scripts/check-wit.sh [ref]    # default: epic-285-wasmtools
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
ref=${1:-epic-285-wasmtools}
repo=heylid/lid-extensions
file=wit/tool-component-0.1.0/tool-component-0.1.0.wit
expected_sha256=c8ce094485008ab5737a244f248347cfc0031329f912cecc82e23b89ea7aaa2f

actual=$(sha256sum "$root/$file" | awk '{print $1}')
if [ "$actual" != "$expected_sha256" ]; then
  echo "error: $file sha256 is $actual, pin is $expected_sha256" >&2
  echo "if this is a deliberate re-vendor, copy the file from $repo@$ref and update the pin" >&2
  exit 1
fi
echo "$file matches its sha256 pin"

remote=$(mktemp)
trap 'rm -f "$remote"' EXIT
if gh api -H "Accept: application/vnd.github.raw" "repos/$repo/contents/$file?ref=$ref" >"$remote" 2>/dev/null && [ -s "$remote" ]; then
  if ! diff -u "$remote" "$root/$file"; then
    echo "error: $file differs from $repo@$ref; copy it again (and update wit/README.md and the pin)" >&2
    exit 1
  fi
  echo "$file is identical to $repo@$ref"
else
  echo "note: no gh access to $repo; remote comparison skipped (sha256 pin enforced above)"
fi
