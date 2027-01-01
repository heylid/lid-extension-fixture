# Fixture setup

The fixture extension is a test double: it writes marker files in the sandbox and calls no service.

- Its one credential slot (`token`) accepts a static secret whose host is `fixture.invalid`.
  Use any placeholder value in tests; nothing is ever sent anywhere.
- The `target` parameter is required (free text, recorded on the instance only).
- The `mode` parameter is `friendly` (default) or `formal`; it changes nothing executable.
- Common failure: creating the instance without the `token` credential. Create the credential
  from the slot first, then the instance.
- Since commit B there is also an optional `greeting` parameter (default `Hello`).

## The `fixture` integration (hooks, epic 230)

A second integration, `fixture`, proves hooks integrations against a fake
provider; it writes no files and runs no scripts. Its `token` slot also
accepts a placeholder static secret (host `fixture.invalid`, or the preview
test server's host in previews). Set `provider_base_url` to the fake
provider (default `https://fixture.invalid`) and install from the instance's
Webhooks actions, or create a manual endpoint and deliver to it — see
`hooks/fixture-guide.md`. Common failure: creating the credential without
covering `provider_base_url`'s host, which fails registration with
`permission_denied`.
