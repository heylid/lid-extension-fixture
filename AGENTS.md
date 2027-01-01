# lid-extension-fixture: agent instructions

Public fixture extension (MIT). Two integrations: `greet2` (the original
sandbox-marker fixture for heylid/lid-system-docs#243) and `fixture` (the
hosted-tools reference for epic heylid/lid-system-docs#285 slice 6, #296).
Epic branches merge only into `epic-285-wasmtools`, never main; PRs into
the epic branch use `Refs #296`-style references, no closing keywords.

## Layout

- `lid-extension.yaml`: the manifest listing both integrations.
- `integrations/greet.yaml`: marker-file fixture (unchanged by #296).
- `integrations/fixture.yaml`: hosted-tools integration — global
  `provider` slot (`platform_credential_slug: fixture-provider`) and user
  `api_token` slot, three `tools:` declarations. Integration name
  `fixture` == component slug == bridge path segment; never rename one
  without the others.
- `tool-components/fixture/`: the Rust guest (`lid:tool-component@0.1.0`).
  Logic is written against a `Host` trait; wasm exports are wasm32-only.
  Unit tests drive fakes — keep the G-list evidence in
  `docs/hosted-tools.md` true when touching operations.
- `wit/tool-component-0.1.0/`: vendored from lid-extensions; never edit
  here (see `wit/README.md`, `scripts/check-wit.sh`).
- `tools/componentize/`: core module to component, no WASI (after lid-aws).
- `tools/check-consistency/`: loads the built wasm, extracts `metadata()`,
  asserts manifest == metadata. Run `scripts/check-consistency.sh`.
- `docs/hosted-tools.md`: slug/slot/tool design, operation inventory,
  fake-provider contract for #297, pin steps (TW18 pin last).

## Commands

```sh
scripts/build.sh [version]          # dist/fixture[-<version>].wasm + SHA256SUMS
scripts/check-consistency.sh        # build + manifest/metadata check (CI)
scripts/repro.sh                    # two builds compared
scripts/check-wit.sh [ref]          # vendored WIT vs lid-extensions
cargo test --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --target wasm32-unknown-unknown -p lid-fixture-tool --locked -- -D warnings
```

## Rules

- Never print a secret. The guest never sees one: `{secret}` markers are
  host-substituted; keep marker placement to the two forms in
  `docs/hosted-tools.md` (header value, constant `bot{secret}` segment).
- Fixed-string guest errors only; never forward provider bodies/URLs.
- A source change to the guest needs a release asset + pin bump in
  lid-extensions (`tool-components.toml`) and lid-profiles
  (`extensions.toml`); pin sha256 comes from a local build, never a guess.
- CI runs on GitHub-hosted runners (public repository).
