# lid-extension-fixture

A public, benign fixture extension for the custom-extensions e2e cases of
heylid/lid-system-docs#243 (implemented in heylid/lid-previews#299). It writes marker files
in a sandbox and calls no service. See `setup.md` in this repo (the extension's setup guide).

Pins used by the tests (recorded in the lid-previewsissues/PR as created):

- `main` commit A — the initial extension (`greet` integration).
- `main` commit B — compatible upgrade (new optional parameter, changed script and guide).
- `main` commit C — breaking change (integration renamed).
- Branches `fixture-invalid`, `fixture-credential-types`, `fixture-name-collision`,
  `fixture-evil-guide` — reachable shas for the refusal/injection cases, each based on A.

## Hosted-tools fixture (epic #285, #296)

Branch `epic-285-wasmtools` adds a second integration, `fixture`
(`integrations/fixture.yaml`), declaring hosted tools implemented by the
Rust wasm component in `tool-components/fixture/` against the vendored
`lid:tool-component@0.1.0` WIT (`wit/`). It is the reference builtin #297's
preview e2e calls: a global-slot `provider_status` tool (platform
credential slug `fixture-provider`, `bot{secret}` path marker), a
user-slot `workspace_lookup` tool (validated segment + `Authorization`
header marker), and a `channel_status` tool sequencing
`lid.channel.lookup` before the provider call.

- Consistency check: `scripts/check-consistency.sh` (manifest ==
  `metadata()`, one slug `fixture` everywhere).
- Build: `scripts/build.sh [version]` -> `dist/fixture[-<version>].wasm`.
- Design, operation inventory, fake-provider contract and pin steps:
  `docs/hosted-tools.md`.
