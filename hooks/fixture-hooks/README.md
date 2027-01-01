# fixture-hooks (fixture hooks component, epic 230)

A minimal but real Lid hooks component (WIT `lid:hooks-component@0.1.0`,
vendored at `wit/hooks.wit` from heylid/lid-extensions `wit/hooks/hooks.wit`)
proving every hooks op against a fake provider API, for
heylid/lid-extension-fixture#1 (epic heylid/lid-system-docs#230, IN6–IN9).
There is no built-in hooks component in lid-extensions yet
(`hooks-components.toml` is empty); besides the WIT, the reference surface
is lid-extensions' hooks engine and its synthetic guest
(`tests/fixtures/hooks-synth.wat`, `tests/hooks.rs`), and this repo's
`types/fixture-token` sandbox-build pattern on the `type-valid` branch.

It is the component declared by `../fixture.yaml` for the `fixture`
integration (`integrations/fixture.yaml` in the extension root):

- types: `fixture.hub_challenged` (direct, fired by Lid after a verified
  hub-style GET handshake) and `fixture.message` (wasm transform fan-out);
- registration: component (auto) mode, `token` credential slot, singleton
  target. Manual endpoints are supported by the platform against the same
  types (see the guide in `../fixture-guide.md`); previews exercise both.

## Build provenance (Lid builds, nothing is uploaded)

Like a custom credential type (epic 262 CT1-B), there is no committed
`.wasm`: Lid's build worker fetches the pinned commit, runs
`sh hooks/fixture-hooks/build.sh`, and registers the bytes it writes to
`hooks/fixture-hooks/dist/hooks.wasm` after validation (imports
`lid:hooks-component/host@0.1.0`, exports `invoke`/`metadata`, ≤ 8 MiB).
To audit what will run, rebuild it yourself:

- Toolchain: `rust-toolchain.toml` pins channel `1.97.1`, target
  `wasm32-unknown-unknown`, profile `minimal`.
- `wasm-tools` 1.264.0 (`cargo install wasm-tools --version 1.264.0 --locked`).
- Dependencies pinned in `Cargo.toml` (`wit-bindgen = "=0.64.0"`,
  `serde_json = "=1.0.154"`); `build.sh` builds `--locked` when
  `Cargo.lock` is present (commit it after the first build).

`metadata()` answers slug `fixture-hooks` and all seven ops:
`register`, `unregister`, `status`, `list_targets`, `verify`,
`verify_challenge`, `transform`.

## Fake provider API

Base URL comes from the call input (`provider_base_url`/`base_url`
anywhere nested, e.g. instance parameters), defaulting to
`https://fixture.invalid`. In previews it is the preview test server's URL.

| op | request | success |
| --- | --- | --- |
| register | `POST {base}/webhooks` body `{url, events, target, secret, verify_token}` | 2xx `{id}` → `{"status":"installed","target":…,"handle":{"id":…,"target":…,"url":…}}` |
| status | `GET {base}/webhooks/{id\|target}` | 2xx → `installed`/`pending`/`failed` from the provider status word; 404 → `missing` |
| unregister | `DELETE {base}/webhooks/{id\|target}` | 2xx or 404 → `uninstalled` (404 adds `"already_gone":true`) |
| list_targets | `GET {base}/targets` | 2xx `{targets:[{id,title\|label\|name}]}` (or a bare array) → `{"targets":[{id,name,label,title}]}` |

`secret` is the literal marker `{{lid:generated-secret}}` and `verify_token`
the literal `{{lid:verify-token}}`: the host substitutes the registration
secret host-side just before sending (lid-extensions EX8), and applies the
`token` slot credential (Bearer) host-side as well. The guest never sees
either secret. Provider failures return
`{"status":"failed","error_category":…,"provider_status":…,"detail":…}` with
IN9 categories (`permission_denied` 401/403, `not_found` 404,
`validation_failed` 400/409/422, `rate_limited` 429,
`provider_unavailable` otherwise, including host refusals). A preview fake
provider only needs these five routes; returning `{"id": "wh_…", "status":
"active"}` from POST is enough for the handle round-trip.

Inputs are tolerant about envelope spellings, because profiles/hooks
orchestration is still landing: the receiver URL may arrive as
`endpoint_url`/`delivery_url`/`callback_url`/`webhook_url`/`receiver_url`/
`url`/`endpoint`; the target as a string or `{id|name|label}` object under
`target`/`target_id`/…; the stored handle as `handle` (object or string),
`webhook_id`/`subscription_id`/`provider_id`/`handle_id`, or a flattened
`id`. Lid's own instance/registration ids are not mistaken for handles.

## verify_challenge (hub-style)

Candidate token from a bare string input, or `token`/`verify_token`/
`hub_verify_token`/`hub.verify_token` (also nested under `query`), compared
with the `secret-equal` hostcall. Output `{"valid":bool}` plus the
`challenge` (and `mode`) echoed **only when valid**, so a wrong token learns
nothing.

## verify (fixture HMAC)

The fixture scheme: header `x-fixture-signature: sha256=<hex>` (the hostcall
also accepts bare hex or base64) carrying HMAC-SHA256 of the **raw body**
under the registration (or slot) secret. The guest extracts the signature
(headers object/array, case-insensitive, or a top-level
`signature`/`signature_hex`) and the raw body (`raw_body`/`body_text`/
`message`, or a string/`payload` field; a parsed-body object is
re-serialised as a fallback), then calls `hmac-verify`. Output
`{"valid":bool}` — bool only, no secret ever crosses.

## transform (pure fan-out)

IN7 input `{meta:{source_event, delivery_id, content_type, received_at},
payload}`; a direct payload without the envelope, a JSON-string payload, a
bare array, and `{"messages":[…]}`/`{"events":[…]}` batches are also
accepted. Each message object becomes one
`{"type":"fixture.message","payload":{id?, channel?, text, sender?,
delivery_id?, received_at?}}` event (`text` from
`text`/`message`/`body`/`content`/`note`; empty-text elements are skipped),
capped at 100 events. Output is `{"events":[…]}`. A payload with no message
text (or unparseable JSON) is a guest error, which the host records as a
failed firing still answered 200 (IN5). Transform makes no hostcalls at
all — the host refuses http/secret access for it anyway.

## Tests

```sh
scripts/test.sh    # build.sh + unit tests + engine tests
```

- Unit tests (`cargo test` in this crate) cover the pure logic: extraction,
  error mapping, target normalisation, challenge/signature parsing, and the
  transform fan-out/cap.
- Engine tests (`engine-tests/`, test-only crate pinned to a lid-extensions
  rev) run the real `dist/hooks.wasm` through lid-extensions' `HooksHost`
  against a wiremock stub of the fake provider — register with host-side
  slot/marker secrets and no secret in the output, IN9 error mapping,
  status/unregister/404 tolerance, list_targets, HMAC verify,
  hub verify_challenge, and pure transform — the same pattern as
  lid-extensions' `tests/hooks.rs` synthetic guest, against the real
  component. The component build never builds this crate.

## Assumptions to re-check when the consumers land

Written against lid-extensions EX8 as merged (`3622c5a`); profiles' hooks
ingest and lid-hooks' receiver were not yet implemented on their epic
branches when this was written, so the following are this fixture's
contract for them to meet or adjust (flagged in the PR):

- Hooks-file key spellings in `../fixture.yaml` follow IN1 literally
  (`signature.scheme: guest` for a guest `verify` op is this fixture's
  spelling; `registration.mode: component`, `delivery.mode: direct|wasm`).
- Op input/output JSON shapes above (especially register's handle, the
  `{"status":"failed",…}` error envelope, and transform's `{"events":[…]}`).
- Both markers substitute the one registration secret the host resolves
  (EX8 engine behaviour today); if generated secret and verify token become
  two values, register sends the right marker in each field already.
- `secret-equal` for the hub token is fed by whichever secret the caller
  resolves for verify ops (registration `hooks_verify`, a slot credential,
  or a per-call `verification_key`); the guest only compares.
