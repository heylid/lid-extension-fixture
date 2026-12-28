# fixture-token (fixture credential type, epic 262)

A minimal Lid credential type (WIT 0.3.0) for the heylid/lid-previews e2e cases of
heylid/lid-system-docs#262 (sub-issue heylid/lid-previews#338, test plan
heylid/lid-system-docs#263). One secret field (`token`); `connect` validates the
`fx-` prefix and stores it; `apply` sets the `authorization` header to
`fixture-token:v1:<token>` on this source (`type-v2` branch: `fixture-token:v2:<token>`,
manifest `version: "2.0.0"`). It calls no service.

## Build provenance (CT1-B: Lid builds, nothing is uploaded)

Lid never runs author-committed wasm (epic 262 decision CT1-B). There is no
committed `.wasm` in this repository: at describe/add/upgrade time Lid's build
worker fetches the pinned commit, runs `sh types/fixture-token/build.sh`, and
registers the bytes it writes to `types/fixture-token/dist/credential-type.wasm`
after validation (component parses, exports the WIT 0.3.0 world, <= 8 MiB).
To audit what will run, rebuild it yourself and compare the source:

- Source template: `assets/builder-templates/rust/` in heylid/lid-sessions at
  `425d881966410f9f855ce4deea52913248610fcc` (epic-262-custom-types), copied here
  with only the crate name (`lid-fixture-token`), the slug/field/hosts and the
  `connect`/`apply` bodies changed.
- `wit/credential-type.wit` is vendored unchanged from the template, whose
  provenance is heylid/lid-credentials `wit/0.3.0/credential-type.wit` at
  `f3a27bb` (epic-262-custom-types) — see the template's README upstream.
- Toolchain: `rust-toolchain.toml` pins channel `1.97.1`, target
  `wasm32-unknown-unknown`, profile `minimal`.
- `wasm-tools` 1.264.0 (`cargo install wasm-tools --version 1.264.0 --locked`).
- Dependency pin: `wit-bindgen = "=0.64.0"` in `Cargo.toml`; `build.sh` builds
  `--locked` when `Cargo.lock` is present.

```sh
./build.sh                     # writes dist/credential-type.wasm (at most 8 MiB)
```

After the first build, commit the generated `Cargo.lock` (`dist/` and `target/`
stay uncommitted, see `.gitignore`): the pin-time rebuild then resolves exactly
what the local build resolved.

## Branch pins (this fixture repo)

Full SHAs are recorded in the lid-previews specs
(`e2e/tests/extended/{api,browser}/custom-credential-types.spec.ts`) and in
heylid/lid-previews#338's PR, as created:

- `type-valid` — extension `fixture` (the `greet` integration, unchanged) plus
  `credential_types: [fixture-token]` in the sandbox-build form:
  `name: fixture-token`, `build: types/fixture-token/build.sh`,
  `output: types/fixture-token/dist/credential-type.wasm`, `version: "1.0.0"`.
- `type-v2` — same extension, type source changed (apply marker `v2`),
  `version: "2.0.0"`: a changed built digest, so an upgrade replaces the
  registered bytes for existing credentials immediately (CT8).
- `type-removed` — the `type-v2` manifest without `credential_types`: removing
  the `fixture-token` slug is a breaking change and the upgrade is refused (CT8).
- `type-collision` — the manifest declares slug `aws` (a built-in type slug):
  refused at describe/add with `credential_type_collision` before any build (CT6).

## Semantics the cases rely on (CT7-B, CT8)

- Switching the extension off suspends the type: no new credential of it can be
  created and it does not execute; credentials are preserved and resume on
  switch-on with no re-pin/rebuild.
- Upgrading to a changed digest replaces the bytes existing credentials run.
- Removing the slug on upgrade is breaking and refused in v1.

## Draft-test locally

Drafts are test-only (24 h, invisible to real resolution). In a Lid builder
session use the hosted `test_credential_type_draft` tool; on a machine that
legitimately holds a lid-credentials service token:

```sh
cp test-fields.example.json test-fields.json   # fake values only, never real secrets
LID_CREDENTIALS_DRAFT_URL=... LID_DRAFT_TOKEN_FILE=... \
LID_ORG_ID=... LID_OWNER=user:<uuid> \
  scripts/test-draft.sh dist/credential-type.wasm fixture-token test-fields.json
```
