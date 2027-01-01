# Fixture hosted tools (epic #285 slice 6, sub-issue #296)

The reference builtin hosted-tool extension that #297's preview e2e
exercises. This file is the contract #297 implements its fake provider
against, and the guest-code evidence #287's checklist requires.

## Naming: one slug everywhere

| Contract | Value |
|---|---|
| Extension (`lid-extension.yaml` `name`) | `fixture` |
| Integration (`integrations/fixture.yaml` `name`) | `fixture` |
| Component `metadata().slug` (`tool-components/fixture/src/lib.rs`) | `fixture` |
| Bridge path (`POST /extension-tools/<integration>/mcp`, #293) | `fixture` |
| Component crate directory (manifest `component:`) | `tool-components/fixture` |
| Release asset (pin `type` + `-<version>.wasm`) | `fixture-0.1.0.wasm` |
| Platform credential slug (global slot) | `fixture_provider` |

`fixture` is this repository's existing extension name. The older
`greet2` integration stays a sandbox-marker fixture; hosted tools get
their own integration instead of overloading it (and instead of adding
slots to an integration whose stored instances would break).
lid-profiles refuses duplicate tool-integration names across builtins,
so `fixture` must stay unique to this repo.

## Slots

| Slot | `secret_source` | Accepts | Purpose |
|---|---|---|---|
| `provider` | `global`, `platform_credential_slug: fixture_provider` | `static-secret`, hosts `[fixture.invalid]` (no placements: lid-profiles refuses path placements in a manifest, and tool path markers are TW4 host substitutions, not credential placements) | Lid-held platform credential the preview provisions under the system principal for slug `fixture_provider`. Secret is token-shaped with no URL-structural characters (`/ ? # @ %`, whitespace/control) or the engine's path rule refuses it (R3). |
| `api_token` | user (absent) | `static-secret`, hosts `[fixture.invalid]`, placement `Authorization: Bearer {secret}` | Caller-supplied placeholder secret for `workspace_lookup`. |

Slot-fit (lid-profiles #289): a credential fits a slot when its type is
accepted and its hosts include the slot's hosts and its placements cover
the slot's placements. So the preview platform credential for
`fixture_provider` must be a `static-secret` covering host
`fixture.invalid`; a user credential for `api_token` must cover that host
and the `authorization` header placement. The tools call only
`fixture.invalid`, which the preview maps to its fake provider through
the `TEST_UPSTREAMS` override (#295) applied *after* the allowlist check.

## Tools and operation inventory (G8)

Complete set of (method, host, path template) the guest can emit,
derived from `tool-components/fixture/src/lib.rs`. Nothing else can be
emitted: method/host/prefix are constants, there are no loops, retries
or second-order fetches.

| Tool | Slot | Steps (budgets) | Operation |
|---|---|---|---|
| `provider_status` | `provider` (global) | 1 http | `GET https://fixture.invalid/bot{secret}/status` — segment is the constant `bot` + literal `{secret}` marker, no argument text (G14). No headers, no body. |
| `workspace_lookup` | `api_token` (user) | 1 http | `GET https://fixture.invalid/workspaces/<workspace>` where `<workspace>` matches `^[a-z][a-z0-9-]{2,31}$`, re-validated in the guest and percent-encoded as one segment (G3). Headers: exactly `Authorization: Bearer {secret}` (G9/G13). |
| `channel_status` | `provider` (global) | 1 `lid-call` + 1 http | Step 1: `lid.channel.lookup` with `{by:"conversation", provider:"fixture", conversation_id, thread_id}` (G22/G23). Step 2, only if the lookup proves `bound:true` **and** a `session_id` that is present and equals the context copy's session (session proof is REQUIRED, G24 — absent or mismatched proof never reaches the provider): the same `GET /bot{secret}/status` as `provider_status`. |

Arguments: `provider_status` `{}`; `workspace_lookup`
`{workspace}` (required); `channel_status` `{conversation_id, thread_id}`
(both required, `^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$`). Unknown or
context-shaped fields are refused guest-side (G31); the host validates
against the same schemas first.

Provider contract for the fake provider (#297): success bodies are
small JSON objects — status: `{"status":"ok"|"degraded"}`; workspace:
`{"workspace":"<id>","plan":"free"|"pro"|"team"}`. The guest extracts
only those fields (G19/G32): provider extras are discarded, a named
workspace that differs from the argument is refused, and every failure
maps to a fixed code (`provider_unauthorized`, `provider_not_found`,
`provider_rate_limited`, `provider_redirect`, `provider_unavailable`,
`provider_refused`, `lid_unavailable`, `lid_refused`, `channel_unbound`,
`invalid_arguments`) with no provider body, URL, header or secret text
(G15/G17). 3xx is mapped, never followed (G12).

Commit budget/sequencing (G26/G27/G28/G30): at most one http call and
at most one lid-call per invocation, zero retries, no argument-sized
loops, deterministic termination. Host budgets (TW16/R1/R5) apply on
top regardless.

## `lid.*` expected preview behaviour

`channel_status` is the `lid.*`-calling tool shape #296 requires,
exercised against fake handlers in the guest's unit tests
(`channel_status_sequences_lookup_before_http`,
`channel_status_fails_closed_before_http`). Real `lid.channel.*`
handlers are #283's; until they exist the engine's lid dispatch fails
closed, so on preview `channel_status` returns `lid_unavailable` and
makes **no** provider call. #297 should assert exactly that (and that
the global credential was not spent), and use `provider_status` /
`workspace_lookup` for its http success + redaction proofs. The fake
lookup contract (`{"bound":bool,"session_id":string}` — session proof
required: bound-without-session and bound-with-wrong-session both
fail closed as `channel_unbound` before any provider call) is this
fixture's; #283 owns the real shape and a pin bump tracks any change.

## Consistency check

`scripts/check-consistency.sh` builds the component, loads the wasm
with stub host functions, extracts `metadata()`, and asserts manifest
tools == metadata tools (name, description, input_schema,
output_schema, credential_slot), slots exist, one slug everywhere, and
the lid-sessions caps. It exits non-zero naming every drift. Mutation
tests in `tools/check-consistency` prove the failure path. This is the
command #298's authoring guide references.

## Release and pins (TW18, pin last)

Release assets follow the `<type>-<version>.wasm` naming the loaders
expect (`fixture-0.1.0.wasm`): `scripts/build.sh 0.1.0` prints the
sha256 from `dist/SHA256SUMS`. An epic-branch preview release is a
pre-release tag (`v0.1.0-rc.N` per the lid-aws pattern this repo
copies); the pin lands after the asset exists:

- `lid-extensions` (`epic-285-wasmtools`): a `[[component]]` entry in
  `tool-components.toml` — `type = "fixture"`,
  `extension = "heylid/lid-extension-fixture"`, `version = "0.1.0"`,
  `url = "https://github.com/heylid/lid-extension-fixture/releases/download/v0.1.0/fixture-0.1.0.wasm"`,
  `sha256 = "<built sha256>"`.
- `lid-profiles` (`epic-285-wasmtools`): a `[[builtin]]` entry in
  `extensions.toml` for `heylid/lid-extension-fixture` at this commit
  (the manifest bake pin), so preview bakes include the `fixture`
  integration. Check the built-in name is not already listed for
  `greet2`'s earlier pins first; this repo was previously pinned by
  commit for the `greet` e2e fixture in previews, not necessarily in
  profiles' `extensions.toml`.

Exact sha256 + asset URL for the built component are recorded in the
#296 PR report; do not hand-edit a pin without a built asset.

## Guest-code checklist evidence (#287 G1-G34)

Evidenced in `tool-components/fixture/src/lib.rs` (unit tests named in
parens) and this inventory: G1 constant methods (all `GET`);
G2 constant host/prefixes; G3 segment validation+encoding
(`workspace_lookup_validates_then_encodes`); G4 no argument-supplied
structure; G5 segment joining, no query/fragment; G6 no second-order
fetch (provider URLs treated as data); G7 no destructive methods;
G8 this inventory; G9 markers only in the two named places;
G10 header preferred where the provider allows it, path only for the
Telegram-shaped fake; G11 only the marked `Authorization` form is ever
set (host strips guessed values, D2); G12 redirect mapped
(`provider_errors_map_to_fixed_codes_without_echo`); G13 closed header
sets; G14 `bot{secret}` segment is template+marker only
(`provider_status_uses_constant_bot_marker_url`); G15/G19 provider
bodies mapped, extras discarded; G16 output schema-shaped, no secrets
(host redaction is the backstop, R8); G17 fixed small errors;
G18 logs are op+status-class only (`logs_never_carry_urls...`);
G20 arguments are ids used only for their operation; G21 context
read-only (`session_id` check only); G22 host context for `lid.*`;
G23/G24 lookup gates the provider call
(`channel_status_fails_closed_before_http`); G25 only
`lid.channel.lookup` is called; G26/G27/G29/G30 one step each, no
retries/loops, schema caps; G31 strict-known arguments guest-side;
G32 field-by-field outputs; G33 strict response parsing; G34 source
pinned by sha (pin-last above). Host-side halves (marker placement
refusals, budgets incl. cumulative R5, context spoofing, redaction)
are #292/#293's, evidenced there.
