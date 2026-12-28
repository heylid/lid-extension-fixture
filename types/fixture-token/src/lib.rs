//! The fixture Lid credential type (WIT 0.3.0, epic heylid/lid-system-docs#262):
//! one secret field (`token`). `connect` validates the `fx-` prefix and stores
//! the token; `apply` sets the `authorization` header to
//! `fixture-token:v1:<token>` (the `type-v2` branch/source returns `v2`).
//! Keep results small (well under 1 MiB lifted per call) and never log
//! credential material.

wit_bindgen::generate!({
    path: "wit",
    world: "credential-type",
});

use lid::credential_type::host;
use lid::credential_type::types::{
    AppliesTo, CommandDef, Delivery, ErrorKind, Field, FieldKind,
};

struct FixtureTokenType;

fn get<'a>(values: &'a [(String, String)], name: &str) -> Option<&'a str> {
    values.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn field(name: &str, label: &str, kind: FieldKind, required: bool) -> Field {
    Field {
        name: name.into(),
        label: label.into(),
        kind,
        required,
        max_length: 4096,
        pattern: None,
        options: vec![],
        shown_when: None,
    }
}

fn fields() -> Vec<Field> {
    vec![field("token", "Token", FieldKind::Secret, true)]
}

impl Guest for FixtureTokenType {
    fn metadata() -> TypeMetadata {
        TypeMetadata {
            slug: "fixture-token".into(),
            name: "Fixture token".into(),
            description: "A fixture Lid credential type (epic 262 e2e): applies a marker header for fx- tokens.".into(),
            fields: fields(),
            commands: vec![CommandDef {
                name: "connect".into(),
                label: "Connect".into(),
                applies_to: AppliesTo::New,
            }],
            // The e2e test server lives under heylid-previews.dev; the *.fixture.invalid
            // pattern stands for the greet slot's (unused here) placeholder host. A bare
            // two-label name is not a valid host pattern (the host requires at least three
            // labels, the last two literal), so the placeholder is declared with a `*` label.
            host_patterns: vec!["**.heylid-previews.dev".into(), "*.fixture.invalid".into()],
            headers: vec!["authorization".into()],
            body_hash: false,
            delivery: Delivery::Proxy,
            on_response: false,
            operations: vec![],
            // Only built-in (pinned) types may declare a sandbox kind; a custom
            // type leaves this unset.
            sandbox: None,
        }
    }

    fn command(
        name: String,
        input: Vec<(String, String)>,
        _existing: Option<Stored>,
        _continuation: Option<Vec<u8>>,
    ) -> Step {
        if name != "connect" {
            return Step::Error(StepError {
                kind: ErrorKind::Refused,
                message: format!("unknown command {name}"),
            });
        }
        let Some(token) = get(&input, "token") else {
            // Ask again with the form (the host has already validated what's present).
            return Step::Form((fields(), vec![]));
        };
        if !token.starts_with("fx-") {
            return Step::Error(StepError {
                kind: ErrorKind::Refused,
                message: "token must start with fx-".into(),
            });
        }
        host::log("fixture-token: connect stored a credential");
        Step::Store(Stored {
            secrets: vec![("token".into(), token.into())],
            fields: vec![],
            state: vec![],
            expires_at: None,
        })
    }

    fn refresh(_current: Stored) -> Refreshed {
        Refreshed::Unchanged
    }

    fn apply(_req: Request, current: Stored) -> Result<Vec<(String, String)>, String> {
        let Some(token) = get(&current.secrets, "token") else {
            return Err("no token is stored for this credential".into());
        };
        if !token.starts_with("fx-") {
            return Err("token must start with fx-".into());
        }
        Ok(vec![("authorization".into(), format!("fixture-token:v1:{token}"))])
    }

    fn operation(_current: Stored, name: String, _input: Vec<(String, String)>) -> Result<OpResult, StepError> {
        Err(StepError {
            kind: ErrorKind::Refused,
            message: format!("unknown operation {name}"),
        })
    }

    fn on_response(_meta: ResponseMeta) -> OnResponseResult {
        OnResponseResult::Allow
    }
}

export!(FixtureTokenType);
