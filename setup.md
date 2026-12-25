# Fixture setup

The fixture extension is a test double: it writes marker files in the sandbox and calls no service.

- Its one credential slot (`token`) accepts a static secret whose host is `fixture.invalid`.
  Use any placeholder value in tests; nothing is ever sent anywhere.
- The `target` parameter is required (free text, recorded on the instance only).
- The `mode` parameter is `friendly` (default) or `formal`; it changes nothing executable.
- Common failure: creating the instance without the `token` credential. Create the credential
  from the slot first, then the instance.
- Since commit B there is also an optional `greeting` parameter (default `Hello`).
