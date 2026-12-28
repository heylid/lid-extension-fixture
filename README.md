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

Epic heylid/lid-system-docs#262 pins (heylid/lid-previews#338; full SHAs recorded in the
lid-previews specs/PR): branches `type-valid`, `type-v2`, `type-removed`, `type-collision`
— each based on the last `greet` pin (B), adding the `fixture-token` credential type in
`types/fixture-token/` (see its README for build provenance; CT1-B sandbox build, no
committed wasm). `main`'s current tree remains the #245 pins above.
