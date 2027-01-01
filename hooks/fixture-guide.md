# Fixture hooks guide

The `fixture` integration is a test double proving Lid's hooks integrations
(epic heylid/lid-system-docs#230). It talks to a fake provider — nothing real
is ever contacted. In previews the provider is the preview test server; by
default `provider_base_url` is `https://fixture.invalid`.

## Credential

Create the `token` credential for the slot first. Any placeholder static
secret works: the host applies it as `Authorization: Bearer …` host-side when
the component calls the fake provider, and the component never sees it. In a
preview, create the credential for the test server's host so the slot's host
rules allow that host.

## Webhooks (auto / component mode)

Pressing **Install** (or Retry/Uninstall/Refresh) on the instance runs the
fixture hooks component:

- `register` POSTs `{provider_base_url}/webhooks` with the receiver URL Lid
  gives it, the event names, and the marker-substituted generated secret and
  verify token. The fake provider stores them and returns an id, which becomes
  the registration's handle.
- `status` GETs `{provider_base_url}/webhooks/{id}`.
- `unregister` DELETEs `{provider_base_url}/webhooks/{id}` (a 404 counts as
  already gone).
- `list_targets` GETs `{provider_base_url}/targets`.

This is a singleton registration: one webhook per instance, for the
instance's `target` parameter (default `default`).

## Manual endpoints

A manually created endpoint (your own URL/secret/verify token) stays
`pending` until the first verified handshake or delivery:

- A GET handshake with `hub.mode`, `hub.verify_token` and `hub.challenge`
  fires `fixture.hub_challenged` when the token matches; Lid echoes the
  challenge back.
- A POST signed with `x-fixture-signature: sha256=<hex HMAC-SHA256 of the raw
  body>` under the endpoint secret fires `fixture.message` events through the
  component's transform.

## Fake provider deliveries

A delivery body is a JSON object for one message —
`{"id": "msg_1", "channel": "general", "text": "hello", "sender": "alice"}` —
or a batch `{"messages": [ … ]}`. The transform fans a batch out into one
`fixture.message` event per message. A body with no message text is a failed
delivery.

Common failure: installing without the `token` credential, or with a
credential whose hosts do not cover `provider_base_url` — the provider calls
are then refused or fail with `permission_denied`.
