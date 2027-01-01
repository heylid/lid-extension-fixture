//! The fixture hosted-tool component (`lid:tool-component@0.1.0`, epic
//! heylid/lid-system-docs#285 slice 6, #296): the reference builtin guest
//! #297's preview e2e exercises and #298's authoring guide describes.
//!
//! Naming alignment (frozen by three contracts): the manifest integration
//! `name` (`fixture`, in `integrations/fixture.yaml`) == this component's
//! `metadata().slug` (`fixture`) == the bridge path segment
//! (`POST /extension-tools/fixture/mcp`). `fixture` is this extension's own
//! name (`lid-extension.yaml`); the pre-existing `greet2` integration is a
//! sandbox-marker fixture, not a hosted-tool integration, so the hosted
//! tools live in their own integration rather than overloading `greet2`.
//!
//! Guest rules (docs/epic-285-security-review.md in lid-system-docs, the
//! G-list; operation inventory in `docs/hosted-tools.md`):
//! - G1/G2/G7: method, scheme, host and path prefix are per-operation
//!   constants in this file. No argument supplies structure (G4).
//! - G3/G5: the one argument-derived path segment (`workspace`) is
//!   allowlist-validated here and percent-encoded as one segment.
//! - G9/G14: the literal `{secret}` marker appears only as
//!   `Authorization: Bearer {secret}` (a header value, workspace_lookup)
//!   and in the constant `bot{secret}` path segment (provider_status,
//!   channel_status) — that segment is built from the constant template
//!   plus the marker only, never with argument text. The guest never sets
//!   any other `Authorization` value: a guessed value would be stripped
//!   host-side (G11/D2); the marked form is the one form the host
//!   substitutes and keeps (proven in lid-extensions #292).
//! - G12/G15/G17/G33: 3xx is mapped, never followed; provider bodies are
//!   parsed strictly and only declared fields are returned, field by
//!   field (G32); every failure is a fixed small code below — never a
//!   secret, a URL, a header value, or upstream/exception text.
//! - G18: logs carry an operation name and a status class only.
//! - G21/G22/G23/G24/G25: context is read-only (only `session_id` is read,
//!   to check a lookup result); `lid.*` is called only with the
//!   registered `lid.channel.lookup` capability and its own arguments;
//!   `channel_status` makes no provider call unless the lookup proves a
//!   binding for the host-held session.
//! - G26/G27/G29/G30: at most one http call per invocation (two tool
//!   steps total for channel_status: one lid-call, one http), no retries,
//!   no loops over argument lists; sizes are schema-capped in
//!   `metadata()` and re-checked here (G31).
//! - G34: pinned by sha256 in lid-extensions' `tool-components.toml`
//!   (TW18, pin last); a source change needs a pin bump and re-review.

#[allow(dead_code, clippy::all, unsafe_op_in_unsafe_fn)]
mod bindings {
    wit_bindgen::generate!({ path: "../../wit/tool-component-0.1.0", world: "tool-component" });
}

use serde_json::{Value, json};

/// The component slug, the manifest integration name, and the bridge path
/// segment: one name everywhere (see the module docs).
pub const SLUG: &str = "fixture";
/// The fake provider host (constant per operation, G2). The preview maps
/// this host to its fake provider through the `TEST_UPSTREAMS` override
/// (#295/#297) after the allowlist check; production has no mapping.
pub const PROVIDER_HOST: &str = "fixture.invalid";
/// The largest provider body the guest will parse. The host allows 1 MiB;
/// these operations need a few hundred bytes, so anything larger is refused
/// rather than parsed (G33).
const MAX_PROVIDER_BODY: usize = 16 * 1024;

// Fixed guest error codes (G17). None carries argument, upstream, or
// exception text; the host maps its own failures to fixed strings too.
const ERR_INVALID_ARGUMENTS: &str = "invalid_arguments";
const ERR_PROVIDER_UNAVAILABLE: &str = "provider_unavailable";
const ERR_PROVIDER_UNAUTHORIZED: &str = "provider_unauthorized";
const ERR_PROVIDER_NOT_FOUND: &str = "provider_not_found";
const ERR_PROVIDER_RATE_LIMITED: &str = "provider_rate_limited";
const ERR_PROVIDER_REDIRECT: &str = "provider_redirect";
const ERR_PROVIDER_REFUSED: &str = "provider_refused";
const ERR_LID_UNAVAILABLE: &str = "lid_unavailable";
const ERR_LID_REFUSED: &str = "lid_refused";
const ERR_CHANNEL_UNBOUND: &str = "channel_unbound";
const ERR_UNKNOWN_TOOL: &str = "unknown_tool";

/// The host functions a guest may call, as the logic sees them. The wasm
/// exports pass the WIT imports in; tests pass fakes. The guest never sees
/// a secret: `{secret}` markers are substituted host-side.
/// One host http answer: `(status, headers, body)`, or a fixed host-side
/// refusal string (the guest maps it to its own fixed codes).
pub type HttpReply = Result<(u16, Vec<(String, String)>, Vec<u8>), String>;

pub trait Host {
    fn http_request(
        &mut self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> HttpReply;
    fn lid_call(&mut self, capability: &str, arguments: &str) -> Result<String, String>;
    fn log(&mut self, line: &str);
}

fn provider_status_input_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "properties": {}})
}

fn workspace_input_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["workspace"],
        "properties": {
            "workspace": {
                "type": "string",
                "minLength": 3,
                "maxLength": 32,
                "pattern": "^[a-z][a-z0-9-]{2,31}$"
            }
        }
    })
}

fn channel_input_schema() -> Value {
    let id = || {
        json!({
            "type": "string",
            "minLength": 1,
            "maxLength": 64,
            "pattern": "^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$"
        })
    };
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["conversation_id", "thread_id"],
        "properties": {"conversation_id": id(), "thread_id": id()}
    })
}

fn status_output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["provider", "status"],
        "properties": {
            "provider": {"type": "string", "const": "fixture"},
            "status": {"type": "string", "enum": ["ok", "degraded"]}
        }
    })
}

/// `metadata()` (TW9): `{slug, tools: [{name, description, input_schema,
/// output_schema?, credential_slot?}]}`. The manifest
/// (`integrations/fixture.yaml`) declares the same tools; the consistency
/// check (`scripts/check-consistency.sh`) fails on any drift.
pub fn metadata_json() -> String {
    json!({
        "slug": SLUG,
        "tools": [
            {
                "name": "provider_status",
                "description": "Call the fake fixture provider's status endpoint with the Lid-provided platform credential (path marker) and return its status.",
                "input_schema": provider_status_input_schema(),
                "output_schema": status_output_schema(),
                "credential_slot": "provider"
            },
            {
                "name": "workspace_lookup",
                "description": "Look up a fixture workspace by validated id with the caller's credential (Authorization header marker) and return its plan.",
                "input_schema": workspace_input_schema(),
                "output_schema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["workspace", "plan"],
                    "properties": {
                        "workspace": {"type": "string"},
                        "plan": {"type": "string", "enum": ["free", "pro", "team"]}
                    }
                },
                "credential_slot": "api_token"
            },
            {
                "name": "channel_status",
                "description": "Check a fixture channel binding through lid.channel.lookup, then call the fake provider status endpoint with the platform credential. Fails closed before any provider call when no binding handler answers.",
                "input_schema": channel_input_schema(),
                "output_schema": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["bound", "provider", "status"],
                    "properties": {
                        "bound": {"type": "boolean", "const": true},
                        "provider": {"type": "string", "const": "fixture"},
                        "status": {"type": "string", "enum": ["ok", "degraded"]}
                    }
                },
                "credential_slot": "provider"
            }
        ]
    })
    .to_string()
}

/// Percent-encode one path segment (G3/G5): RFC 3986 unreserved characters
/// pass through; every other byte becomes `%XX`. Validated inputs here are
/// already unreserved-only, so this is defence in depth, and it is unit
/// tested directly with separator/traversal text.
pub fn percent_encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for &b in segment.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The workspaces URL: constant scheme/host/prefix (G2) plus the one
/// validated, encoded segment (G3). No query, no fragment (G5).
pub fn workspace_url(workspace: &str) -> String {
    format!(
        "https://{PROVIDER_HOST}/workspaces/{}",
        percent_encode_segment(workspace)
    )
}

/// The provider-status URL (G2/G14): the `bot{secret}` segment is the
/// constant template `bot` + the literal marker, with no argument-derived
/// text in the segment (G14). Telegram-style path placement, because the
/// fake provider's API requires it (G10).
pub fn provider_status_url() -> String {
    format!("https://{PROVIDER_HOST}/bot{{secret}}/status")
}

fn parse_arguments(arguments: &str, allowed: &[&str]) -> Result<Value, String> {
    let value: Value =
        serde_json::from_str(arguments).map_err(|_| ERR_INVALID_ARGUMENTS.to_string())?;
    let obj = value
        .as_object()
        .ok_or_else(|| ERR_INVALID_ARGUMENTS.to_string())?;
    // G31: strict-known arguments. Unknown fields — including every
    // context-shaped name — are refused before any step.
    if obj.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(ERR_INVALID_ARGUMENTS.to_string());
    }
    Ok(value)
}

fn required_string<'a>(obj: &'a Value, name: &str) -> Result<&'a str, String> {
    obj.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| ERR_INVALID_ARGUMENTS.to_string())
}

/// G3, applied again guest-side (G31): `workspace` is
/// `^[a-z][a-z0-9-]{2,31}$` (3..=32 chars).
fn validate_workspace(s: &str) -> Result<(), String> {
    let ok = (3..=32).contains(&s.len())
        && s.as_bytes().first().is_some_and(|b| b.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(ERR_INVALID_ARGUMENTS.to_string())
    }
}

/// G3, applied again guest-side (G31): channel ids are
/// `^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$` (1..=64 chars).
fn validate_channel_id(s: &str) -> Result<(), String> {
    let ok = !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(ERR_INVALID_ARGUMENTS.to_string())
    }
}

/// Map a provider status to the fixed guest codes (G15/G17); 3xx is an
/// error, never a follow (G12).
fn status_error(status: u16) -> String {
    match status {
        401 | 403 => ERR_PROVIDER_UNAUTHORIZED,
        404 => ERR_PROVIDER_NOT_FOUND,
        429 => ERR_PROVIDER_RATE_LIMITED,
        300..=399 => ERR_PROVIDER_REDIRECT,
        500..=599 => ERR_PROVIDER_UNAVAILABLE,
        _ => ERR_PROVIDER_REFUSED,
    }
    .to_string()
}

fn parse_provider_object(body: &[u8]) -> Result<Value, String> {
    if body.len() > MAX_PROVIDER_BODY {
        return Err(ERR_PROVIDER_REFUSED.to_string());
    }
    let text = std::str::from_utf8(body).map_err(|_| ERR_PROVIDER_REFUSED.to_string())?;
    let value: Value = serde_json::from_str(text).map_err(|_| ERR_PROVIDER_REFUSED.to_string())?;
    if value.as_object().is_none() {
        return Err(ERR_PROVIDER_REFUSED.to_string());
    }
    Ok(value)
}

fn provider_status_value(status: &str) -> Result<Value, String> {
    match status {
        "ok" | "degraded" => Ok(json!({"provider": "fixture", "status": status})),
        _ => Err(ERR_PROVIDER_REFUSED.to_string()),
    }
}

/// One `GET /bot{secret}/status` step (G26: exactly one http call), shared
/// by `provider_status` and the second step of `channel_status`. Returns
/// the validated status enum only; the rest of the body is discarded (G19).
fn call_provider_status(host: &mut impl Host) -> Result<String, String> {
    let url = provider_status_url();
    let (status, _headers, body) = host
        .http_request("GET", &url, &[], &[])
        .map_err(|_| ERR_PROVIDER_UNAVAILABLE.to_string())?;
    host.log(&format!(
        "provider_status http_status_class={}",
        status / 100
    ));
    if !(200..300).contains(&status) {
        return Err(status_error(status));
    }
    let value = parse_provider_object(&body)?;
    let status = value
        .get("status")
        .and_then(Value::as_str)
        .ok_or_else(|| ERR_PROVIDER_REFUSED.to_string())?;
    // Validate the enum here too, so callers only ever see ok/degraded.
    provider_status_value(status)?;
    Ok(status.to_string())
}

fn provider_status(host: &mut impl Host, arguments: &str) -> Result<String, String> {
    parse_arguments(arguments, &[])?;
    let status = call_provider_status(host)?;
    Ok(json!({"provider": "fixture", "status": status}).to_string())
}

fn workspace_lookup(host: &mut impl Host, arguments: &str) -> Result<String, String> {
    let args = parse_arguments(arguments, &["workspace"])?;
    let workspace = required_string(&args, "workspace")?;
    validate_workspace(workspace)?;
    let url = workspace_url(workspace);
    // The one header this operation sets (G13). Its value is the literal
    // marker form only (G9/G11 discussion in the module docs): the host
    // substitutes the bound user credential's secret and strips any
    // unmarked Authorization a guest might guess.
    let headers = [("authorization".to_string(), "Bearer {secret}".to_string())];
    let (status, _resp_headers, body) = host
        .http_request("GET", &url, &headers, &[])
        .map_err(|_| ERR_PROVIDER_UNAVAILABLE.to_string())?;
    host.log(&format!(
        "workspace_lookup http_status_class={}",
        status / 100
    ));
    if !(200..300).contains(&status) {
        return Err(status_error(status));
    }
    let value = parse_provider_object(&body)?;
    // If the provider names a workspace, it must be the validated one we
    // asked for; a mismatch is a refused answer, not output (G33).
    if let Some(named) = value.get("workspace")
        && named.as_str() != Some(workspace)
    {
        return Err(ERR_PROVIDER_REFUSED.to_string());
    }
    let plan = value
        .get("plan")
        .and_then(Value::as_str)
        .ok_or_else(|| ERR_PROVIDER_REFUSED.to_string())?;
    match plan {
        "free" | "pro" | "team" => {}
        _ => return Err(ERR_PROVIDER_REFUSED.to_string()),
    }
    // Field-by-field output (G32): the validated argument id and the
    // validated plan enum. The provider body is never forwarded.
    Ok(json!({"workspace": workspace, "plan": plan}).to_string())
}

/// The `session_id` from the guest's read-only context copy, when present.
/// Used only to check a lookup result (G24); it is never sent anywhere
/// (G21/G22: hostcalls carry the host-held context, not this copy).
fn context_session_id(context: &str) -> Option<String> {
    let value: Value = serde_json::from_str(context).ok()?;
    value.get("session_id")?.as_str().map(str::to_string)
}

fn channel_status(host: &mut impl Host, arguments: &str, context: &str) -> Result<String, String> {
    let args = parse_arguments(arguments, &["conversation_id", "thread_id"])?;
    let conversation_id = required_string(&args, "conversation_id")?;
    validate_channel_id(conversation_id)?;
    let thread_id = required_string(&args, "thread_id")?;
    validate_channel_id(thread_id)?;

    // Step 1 (G22/G23/G25): the one registered capability this guest calls,
    // with only its own arguments — no org/session/principal fields (the
    // host attaches its held context). Until #283's handlers exist the
    // engine fails closed here, and this tool returns `lid_unavailable`
    // having made no provider call (documented in docs/hosted-tools.md).
    let lid_args = json!({
        "by": "conversation",
        "provider": "fixture",
        "conversation_id": conversation_id,
        "thread_id": thread_id,
    })
    .to_string();
    let raw = host
        .lid_call("lid.channel.lookup", &lid_args)
        .map_err(|_| ERR_LID_UNAVAILABLE.to_string())?;
    host.log("channel_status lid_lookup=answered");
    // G24: honour the binding answer, with REQUIRED session proof. The
    // fixture contract with the fake handler is
    // `{"bound": bool, "session_id": string}`: bound must be true AND
    // session_id must be present and equal the context copy's session.
    // Absent, non-string, or mismatched proof fails closed with
    // `channel_unbound` (the same code as an unbound lookup: in both
    // cases there is no proven binding for this session, and the guest
    // must not spend the credential on a guess).
    let value: Value = serde_json::from_str(&raw).map_err(|_| ERR_LID_REFUSED.to_string())?;
    if value.as_object().is_none() {
        return Err(ERR_LID_REFUSED.to_string());
    }
    match value.get("bound") {
        Some(Value::Bool(true)) => {}
        Some(Value::Bool(false)) => return Err(ERR_CHANNEL_UNBOUND.to_string()),
        _ => return Err(ERR_LID_REFUSED.to_string()),
    }
    let named = value
        .get("session_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ERR_CHANNEL_UNBOUND.to_string())?;
    if context_session_id(context).as_deref() != Some(named) {
        return Err(ERR_CHANNEL_UNBOUND.to_string());
    }

    // Step 2: only now spend the bound (global) credential (G23).
    let status = call_provider_status(host)?;
    Ok(json!({"bound": true, "provider": "fixture", "status": status}).to_string())
}

/// `invoke(tool, arguments, context)`: arguments and context are JSON text;
/// the result is JSON text on success and a fixed guest code on failure.
pub fn invoke_with(
    host: &mut impl Host,
    tool: &str,
    arguments: &str,
    context: &str,
) -> Result<String, String> {
    match tool {
        "provider_status" => provider_status(host, arguments),
        "workspace_lookup" => workspace_lookup(host, arguments),
        "channel_status" => channel_status(host, arguments, context),
        _ => Err(ERR_UNKNOWN_TOOL.to_string()),
    }
}

// ---- the component's exports (wasm32 only; host tests use invoke_with) ----

#[cfg(target_arch = "wasm32")]
mod component {
    use super::bindings::lid::tool_component::host;
    use super::*;

    struct WasmHost;

    impl Host for WasmHost {
        fn http_request(
            &mut self,
            method: &str,
            url: &str,
            headers: &[(String, String)],
            body: &[u8],
        ) -> HttpReply {
            host::http_request(method, url, headers, body)
        }

        fn lid_call(&mut self, capability: &str, arguments: &str) -> Result<String, String> {
            host::lid_call(capability, arguments)
        }

        fn log(&mut self, line: &str) {
            host::log(line);
        }
    }

    struct Component;

    impl bindings::Guest for Component {
        fn invoke(tool: String, arguments: String, context: String) -> Result<String, String> {
            super::invoke_with(&mut WasmHost, &tool, &arguments, &context)
        }

        fn metadata() -> String {
            super::metadata_json()
        }
    }

    bindings::export!(Component with_types_in bindings);
}

#[cfg(test)]
mod tests {
    use super::*;

    type RecordedHttpCall = (String, String, Vec<(String, String)>, Vec<u8>);

    /// Records every hostcall and answers from canned scripts, so the
    /// sequencing assertions below are about calls made (or not made).
    #[derive(Debug, Default)]
    struct Fake {
        http_calls: Vec<RecordedHttpCall>,
        lid_calls: Vec<(String, String)>,
        logs: Vec<String>,
        http_reply: Option<HttpReply>,
        lid_reply: Option<Result<String, String>>,
    }

    impl Fake {
        fn http_ok(body: &str) -> Self {
            Fake {
                http_reply: Some(Ok((200, vec![], body.as_bytes().to_vec()))),
                ..Fake::default()
            }
        }
        fn lid_ok(body: &str) -> Self {
            Fake {
                lid_reply: Some(Ok(body.to_string())),
                ..Fake::default()
            }
        }
    }

    impl Host for Fake {
        fn http_request(
            &mut self,
            method: &str,
            url: &str,
            headers: &[(String, String)],
            body: &[u8],
        ) -> HttpReply {
            self.http_calls.push((
                method.to_string(),
                url.to_string(),
                headers.to_vec(),
                body.to_vec(),
            ));
            self.http_reply.clone().expect("test sets http_reply")
        }

        fn lid_call(&mut self, capability: &str, arguments: &str) -> Result<String, String> {
            self.lid_calls
                .push((capability.to_string(), arguments.to_string()));
            self.lid_reply.clone().expect("test sets lid_reply")
        }

        fn log(&mut self, line: &str) {
            self.logs.push(line.to_string());
        }
    }

    const CTX: &str =
        r#"{"organization_id":"org-1","session_id":"sess-1","principal_user_id":"user-1"}"#;

    #[test]
    fn metadata_is_the_declared_shape() {
        let value: Value = serde_json::from_str(&metadata_json()).unwrap();
        assert_eq!(value["slug"], "fixture");
        let tools = value["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            ["provider_status", "workspace_lookup", "channel_status"]
        );
        for tool in tools {
            assert!(tool["input_schema"]["type"] == "object");
            assert!(tool["output_schema"]["type"] == "object", "{tool}");
            assert!(!tool["credential_slot"].as_str().unwrap().is_empty());
        }
    }

    #[test]
    fn provider_status_uses_constant_bot_marker_url() {
        let mut fake = Fake::http_ok(r#"{"status":"ok","ignored":"Bearer nope"}"#);
        let out = invoke_with(&mut fake, "provider_status", "{}", CTX).unwrap();
        assert_eq!(out, r#"{"provider":"fixture","status":"ok"}"#);
        assert_eq!(fake.http_calls.len(), 1);
        let (method, url, headers, body) = &fake.http_calls[0];
        assert_eq!(method, "GET");
        // G14: the whole segment is the constant template + marker.
        assert_eq!(url, "https://fixture.invalid/bot{secret}/status");
        assert!(headers.is_empty());
        assert!(body.is_empty());
        assert!(!out.contains("nope"), "provider extras are never forwarded");
    }

    #[test]
    fn provider_status_rejects_arguments_and_unknown_tools() {
        let mut fake = Fake::default();
        assert_eq!(
            invoke_with(&mut fake, "provider_status", r#"{"session_id":"x"}"#, CTX),
            Err(ERR_INVALID_ARGUMENTS.to_string())
        );
        assert_eq!(
            invoke_with(&mut fake, "provider_status", "[]", CTX),
            Err(ERR_INVALID_ARGUMENTS.to_string())
        );
        assert_eq!(
            invoke_with(&mut fake, "nope", "{}", CTX),
            Err(ERR_UNKNOWN_TOOL.to_string())
        );
        assert!(fake.http_calls.is_empty());
    }

    #[test]
    fn workspace_lookup_validates_then_encodes() {
        // G2/G3 evidence: traversal/separator smuggling is refused before
        // any http call; the one valid shape goes out as one segment.
        for bad in ["../etc", "a/b", "a%2fb", "Aabc", "ab", "a_b", "-abc", ""] {
            let mut fake = Fake::default();
            let args = json!({"workspace": bad}).to_string();
            assert_eq!(
                invoke_with(&mut fake, "workspace_lookup", &args, CTX),
                Err(ERR_INVALID_ARGUMENTS.to_string()),
                "workspace {bad:?}"
            );
            assert!(fake.http_calls.is_empty(), "workspace {bad:?}");
        }
        assert_eq!(percent_encode_segment("../a b?c"), "..%2Fa%20b%3Fc");
        assert_eq!(percent_encode_segment("a-b_c.1~"), "a-b_c.1~");

        let mut fake = Fake::http_ok(r#"{"workspace":"acme-1","plan":"pro","debug":"Bearer x"}"#);
        let out = invoke_with(
            &mut fake,
            "workspace_lookup",
            r#"{"workspace":"acme-1"}"#,
            CTX,
        )
        .unwrap();
        assert_eq!(out, r#"{"plan":"pro","workspace":"acme-1"}"#);
        let (method, url, headers, _) = &fake.http_calls[0];
        assert_eq!(method, "GET");
        assert_eq!(url, "https://fixture.invalid/workspaces/acme-1");
        // The closed header set: exactly the marker form, nothing guessed.
        assert_eq!(
            headers,
            &vec![("authorization".to_string(), "Bearer {secret}".to_string())]
        );
    }

    #[test]
    fn workspace_lookup_refuses_mismatched_or_unmapped_answers() {
        let mut fake = Fake::http_ok(r#"{"workspace":"other-1","plan":"pro"}"#);
        assert_eq!(
            invoke_with(
                &mut fake,
                "workspace_lookup",
                r#"{"workspace":"acme-1"}"#,
                CTX
            ),
            Err(ERR_PROVIDER_REFUSED.to_string())
        );
        let mut fake = Fake::http_ok(r#"{"plan":"enterprise"}"#);
        assert_eq!(
            invoke_with(
                &mut fake,
                "workspace_lookup",
                r#"{"workspace":"acme-1"}"#,
                CTX
            ),
            Err(ERR_PROVIDER_REFUSED.to_string())
        );
    }

    #[test]
    fn provider_errors_map_to_fixed_codes_without_echo() {
        // G15/G17: a 401 body carrying a token-shaped string surfaces only
        // the fixed code; a redirect is never followed (G12).
        let mut fake = Fake {
            http_reply: Some(Ok((401, vec![], b"token abc-secret".to_vec()))),
            ..Fake::default()
        };
        let err = invoke_with(&mut fake, "provider_status", "{}", CTX).unwrap_err();
        assert_eq!(err, ERR_PROVIDER_UNAUTHORIZED);
        assert!(!err.contains("abc-secret"));

        for (status, code) in [
            (302, ERR_PROVIDER_REDIRECT),
            (404, ERR_PROVIDER_NOT_FOUND),
            (429, ERR_PROVIDER_RATE_LIMITED),
            (503, ERR_PROVIDER_UNAVAILABLE),
            (418, ERR_PROVIDER_REFUSED),
        ] {
            let mut fake = Fake {
                http_reply: Some(Ok((status, vec![], b"{}".to_vec()))),
                ..Fake::default()
            };
            assert_eq!(
                invoke_with(&mut fake, "provider_status", "{}", CTX),
                Err(code.to_string()),
                "status {status}"
            );
            assert_eq!(fake.http_calls.len(), 1, "no retry/follow for {status}");
        }
        let mut fake = Fake {
            http_reply: Some(Err("dial failed with Bearer abc".to_string())),
            ..Fake::default()
        };
        assert_eq!(
            invoke_with(&mut fake, "provider_status", "{}", CTX),
            Err(ERR_PROVIDER_UNAVAILABLE.to_string())
        );
    }

    #[test]
    fn channel_status_sequences_lookup_before_http() {
        let mut fake = Fake {
            http_reply: Some(Ok((200, vec![], br#"{"status":"degraded"}"#.to_vec()))),
            ..Fake::default()
        };
        fake.lid_reply = Some(Ok(r#"{"bound":true,"session_id":"sess-1"}"#.to_string()));
        let out = invoke_with(
            &mut fake,
            "channel_status",
            r#"{"conversation_id":"conv-1","thread_id":"thr_2"}"#,
            CTX,
        )
        .unwrap();
        assert_eq!(
            out,
            r#"{"bound":true,"provider":"fixture","status":"degraded"}"#
        );
        // G22: only the registered capability, only its own arguments.
        assert_eq!(fake.lid_calls.len(), 1);
        assert_eq!(fake.lid_calls[0].0, "lid.channel.lookup");
        let lid_args: Value = serde_json::from_str(&fake.lid_calls[0].1).unwrap();
        assert_eq!(
            lid_args,
            json!({"by":"conversation","provider":"fixture","conversation_id":"conv-1","thread_id":"thr_2"})
        );
        assert_eq!(fake.http_calls.len(), 1);
        assert_eq!(
            fake.http_calls[0].1,
            "https://fixture.invalid/bot{secret}/status"
        );
    }

    #[test]
    fn channel_status_fails_closed_before_http() {
        // G23/G24/G28: unavailable, unbound, missing-session-proof,
        // mismatched-session, and malformed lookups all stop before the
        // provider call. Session proof is REQUIRED (reviewer fix round):
        // bound:true alone never spends the credential.
        let cases: Vec<(Fake, &str)> = vec![
            (
                Fake {
                    lid_reply: Some(Err("lid service unavailable".into())),
                    ..Fake::default()
                },
                ERR_LID_UNAVAILABLE,
            ),
            (Fake::lid_ok(r#"{"bound":false}"#), ERR_CHANNEL_UNBOUND),
            // bound:true with NO session_id: refused, zero http (pinned).
            (Fake::lid_ok(r#"{"bound":true}"#), ERR_CHANNEL_UNBOUND),
            // bound:true with a non-string session_id: refused too.
            (
                Fake::lid_ok(r#"{"bound":true,"session_id":7}"#),
                ERR_CHANNEL_UNBOUND,
            ),
            (
                // bound:true with the WRONG session: refused, zero http (pinned).
                Fake::lid_ok(r#"{"bound":true,"session_id":"sess-2"}"#),
                ERR_CHANNEL_UNBOUND,
            ),
            (Fake::lid_ok(r#"{"something":1}"#), ERR_LID_REFUSED),
            (Fake::lid_ok("not json"), ERR_LID_REFUSED),
        ];
        for (mut fake, code) in cases {
            assert_eq!(
                invoke_with(
                    &mut fake,
                    "channel_status",
                    r#"{"conversation_id":"conv-1","thread_id":"thr-1"}"#,
                    CTX,
                ),
                Err(code.to_string()),
                "{fake:?}"
            );
            assert!(fake.http_calls.is_empty(), "no http after a failed lookup");
        }
    }

    #[test]
    fn channel_status_rejects_bad_ids_before_any_call() {
        for bad in [
            r#"{"conversation_id":"../x","thread_id":"t1"}"#,
            r#"{"conversation_id":"c1"}"#,
            r#"{"conversation_id":"c1","thread_id":"t1","session_id":"s"}"#,
        ] {
            let mut fake = Fake::default();
            assert_eq!(
                invoke_with(&mut fake, "channel_status", bad, CTX),
                Err(ERR_INVALID_ARGUMENTS.to_string()),
                "{bad}"
            );
            assert!(fake.lid_calls.is_empty() && fake.http_calls.is_empty());
        }
    }

    #[test]
    fn logs_never_carry_urls_headers_or_bodies() {
        let mut fake = Fake::http_ok(r#"{"status":"ok"}"#);
        invoke_with(&mut fake, "provider_status", "{}", CTX).unwrap();
        for line in &fake.logs {
            assert!(
                !line.contains("http://") && !line.contains("https://"),
                "{line}"
            );
            assert!(
                !line.contains("Bearer") && !line.contains("{secret}"),
                "{line}"
            );
            assert!(!line.contains("status\":\"ok"), "{line}");
        }
    }
}
