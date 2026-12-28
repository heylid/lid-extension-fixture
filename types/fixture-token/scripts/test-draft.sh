#!/usr/bin/env bash
# Draft test harness (epic 262 CT11): register a built credential-type wasm as a
# 24 h draft and invoke its metadata/command, printing each answer readably.
#
# Usage: scripts/test-draft.sh <wasm-path> <slug> <test-fields.json> [--command NAME]
#
# Environment (all required):
#   LID_CREDENTIALS_DRAFT_URL   base URL of lid-credentials' internal API, e.g.
#                               http://lid-credentials-internal.lid-credentials.svc.cluster.local:8081
#   LID_DRAFT_TOKEN             a lid-sessions service-account token for lid-credentials
#                               (the draft endpoints admit only that subject), or
#   LID_DRAFT_TOKEN_FILE        path to a file holding that token
#   LID_ORG_ID                  organization UUID the draft is registered under
#   LID_OWNER                   owner principal, `user:<uuid>`
#
# A Lid sandbox has NONE of these: its environment is the CA bundle, the egress
# proxy variables and bound-credential dummies only, and the draft endpoints
# refuse every subject but lid-sessions. Inside a Lid sandbox or a builder
# session, do not expect this script to authenticate: use the builder agent's
# hosted `test_credential_type_draft` tool instead, which reads the wasm through
# the sandbox driver and calls the same endpoints with the service token
# server-side. This script is for a machine that legitimately holds the token
# (a Lid developer's machine or CI), as the reference implementation of the
# draft test loop.
#
# Drafts are test-only (24 h TTL): they never satisfy real resolution, create no
# credential, and vanish when they expire. A real type is registered only when
# an owner pins this source in Configure Lid and lid-profiles rebuilds it there
# (CT1-B) — smoke-test a real credential after pinning.
set -euo pipefail

MAX_WASM_BYTES=8388608

usage() {
    echo "usage: $0 <wasm-path> <slug> <test-fields.json> [--command NAME]" >&2
}

command_name=connect
positional=()
while [ "$#" -gt 0 ]; do
    case "$1" in
        --command)
            [ "$#" -ge 2 ] || { echo "error: --command needs a command name" >&2; usage; exit 2; }
            command_name=$2
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        --*)
            echo "error: unknown option $1" >&2
            usage
            exit 2
            ;;
        *)
            positional+=("$1")
            shift
            ;;
    esac
done

if [ "${#positional[@]}" -ne 3 ]; then
    echo "error: expected <wasm-path> <slug> <test-fields.json>" >&2
    usage
    exit 2
fi
wasm=${positional[0]}
slug=${positional[1]}
fields_file=${positional[2]}

command -v python3 >/dev/null 2>&1 || { echo "error: python3 is required (no jq is used)" >&2; exit 2; }
[ -f "$wasm" ] || { echo "error: wasm file not found: $wasm" >&2; exit 2; }
[ -f "$fields_file" ] || { echo "error: test-fields file not found: $fields_file" >&2; exit 2; }

size=$(wc -c < "$wasm" | tr -d ' ')
if [ "$size" -gt "$MAX_WASM_BYTES" ]; then
    echo "error: $wasm is $size bytes; a credential type wasm is at most $MAX_WASM_BYTES bytes (8 MiB)" >&2
    exit 2
fi

LID_CREDENTIALS_DRAFT_URL=${LID_CREDENTIALS_DRAFT_URL:-}
if [ -z "$LID_CREDENTIALS_DRAFT_URL" ]; then
    echo "error: LID_CREDENTIALS_DRAFT_URL is not set." >&2
    echo "       A Lid sandbox holds no lid-credentials service token, so this cannot" >&2
    echo "       run there: in a builder session use the hosted test_credential_type_draft tool." >&2
    exit 2
fi
token=${LID_DRAFT_TOKEN:-}
if [ -z "$token" ] && [ -n "${LID_DRAFT_TOKEN_FILE:-}" ]; then
    [ -f "$LID_DRAFT_TOKEN_FILE" ] || { echo "error: LID_DRAFT_TOKEN_FILE not found: $LID_DRAFT_TOKEN_FILE" >&2; exit 2; }
    token=$(cat "$LID_DRAFT_TOKEN_FILE")
fi
if [ -z "$token" ]; then
    echo "error: neither LID_DRAFT_TOKEN nor LID_DRAFT_TOKEN_FILE is set." >&2
    echo "       A Lid sandbox holds no lid-credentials service token, so this cannot" >&2
    echo "       run there: in a builder session use the hosted test_credential_type_draft tool." >&2
    exit 2
fi
[ -n "${LID_ORG_ID:-}" ] || { echo "error: LID_ORG_ID is not set" >&2; exit 2; }
[ -n "${LID_OWNER:-}" ] || { echo "error: LID_OWNER is not set (user:<uuid>)" >&2; exit 2; }

export TEST_DRAFT_WASM="$wasm" TEST_DRAFT_SLUG="$slug" TEST_DRAFT_FIELDS="$fields_file" TEST_DRAFT_COMMAND="$command_name"

python3 - <<'PY'
import base64
import json
import os
import sys
import urllib.error
import urllib.request

base = os.environ["LID_CREDENTIALS_DRAFT_URL"].rstrip("/")
token = os.environ.get("LID_DRAFT_TOKEN", "")
if not token and os.environ.get("LID_DRAFT_TOKEN_FILE"):
    token = open(os.environ["LID_DRAFT_TOKEN_FILE"]).read().strip()
org = os.environ["LID_ORG_ID"]
owner = os.environ["LID_OWNER"]
slug = os.environ["TEST_DRAFT_SLUG"]
command = os.environ["TEST_DRAFT_COMMAND"]

try:
    with open(os.environ["TEST_DRAFT_FIELDS"]) as f:
        values = json.load(f)
except (OSError, ValueError) as e:
    print(f"error: cannot read test fields: {e}", file=sys.stderr)
    sys.exit(2)
if not isinstance(values, dict) or not all(
    isinstance(k, str) and isinstance(v, str) for k, v in values.items()
):
    print("error: test fields must be a JSON object of string to string", file=sys.stderr)
    sys.exit(2)

with open(os.environ["TEST_DRAFT_WASM"], "rb") as f:
    wasm_b64 = base64.b64encode(f.read()).decode()


def call(path, body):
    req = urllib.request.Request(
        base + path,
        data=json.dumps(body).encode(),
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
        },
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=120) as resp:
            return json.loads(resp.read().decode())
    except urllib.error.HTTPError as e:
        detail = e.read().decode(errors="replace").strip()
        print(f"error: {path} refused with HTTP {e.code}: {detail or e.reason}", file=sys.stderr)
        sys.exit(1)
    except (urllib.error.URLError, TimeoutError) as e:
        print(f"error: {path} could not be reached: {e}", file=sys.stderr)
        sys.exit(1)


registered = call(
    "/internal/v1/credential-type-drafts",
    {
        "organization": org,
        "owner": owner,
        "slug": slug,
        "wasm_b64": wasm_b64,
        "ttl_s": 86400,
    },
)
print("registered draft:")
print(json.dumps(registered, indent=2))

for op, extra in (
    ("metadata", {}),
    ("command", {"command": command, "values": values}),
):
    body = {"organization": org, "owner": owner, "slug": slug, "op": op}
    body.update(extra)
    answer = call("/internal/v1/credential-type-drafts/invoke", body)
    print(f"{op} result:")
    print(json.dumps(answer.get("result"), indent=2))
PY
