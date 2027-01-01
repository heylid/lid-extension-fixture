# lid-extension-fixture

A public, benign fixture extension for the custom-extensions e2e cases of
heylid/lid-system-docs#243 (implemented in heylid/lid-previews#299). It writes marker files
in a sandbox and calls no service. See `setup.md` in this repo (the extension's setup guide).

On the epic-230 branch it also proves Lid hooks integrations
(heylid/lid-system-docs#230, sub-issue heylid/lid-extension-fixture#1): the `fixture`
integration (`integrations/fixture.yaml`) with the hooks declaration in `hooks/fixture.yaml`
and a sandbox-built hooks component in `hooks/fixture-hooks/` implementing
register/unregister/status/list_targets against a fake provider API,
hub-style `verify_challenge`, fixture-HMAC `verify`, and a pure fan-out
`transform`, for the types `fixture.hub_challenged` (direct) and
`fixture.message` (wasm). Manual endpoints and component (auto)
registration are both exercised against those types by the preview specs;
see `hooks/fixture-guide.md` and `hooks/fixture-hooks/README.md` for the
fake-provider contract and op shapes. Note: `main`'s validator still
refuses the `hooks` key (reserved until epic 230's ingest lands), so this
only loads on the epic-230 stack.

Pins used by the tests (recorded in the lid-previewsissues/PR as created):

- `main` commit A — the initial extension (`greet` integration).
- `main` commit B — compatible upgrade (new optional parameter, changed script and guide).
- `main` commit C — breaking change (integration renamed).
- Branches `fixture-invalid`, `fixture-credential-types`, `fixture-name-collision`,
  `fixture-evil-guide` — reachable shas for the refusal/injection cases, each based on A.
