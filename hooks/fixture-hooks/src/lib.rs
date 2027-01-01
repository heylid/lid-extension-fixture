//! The fixture hooks component (epic heylid/lid-system-docs#230, IN6-IN9;
//! sub-issue heylid/lid-extension-fixture#1). One component proving every
//! hooks op against a fake provider API:
//!
//! - `register`/`unregister`/`status`/`list_targets` (install-time, http
//!   hostcall only): POST/DELETE/GET `{provider_base_url}/webhooks[/{id}]`
//!   and GET `{provider_base_url}/targets`. The host applies the bound slot
//!   credential and substitutes the `{{lid:generated-secret}}` /
//!   `{{lid:verify-token}}` markers host-side; this guest never sees a secret.
//! - `verify_challenge`: hub-style token compare via the `secret-equal`
//!   hostcall (bool only).
//! - `verify`: the fixture HMAC scheme (`x-fixture-signature: sha256=<hex
//!   HMAC-SHA256 of the raw body>`) via the `hmac-verify` hostcall (bool only).
//! - `transform`: pure fan-out of a native delivery into `fixture.message`
//!   events. No hostcalls are made (the host refuses http/secret access here).
//!
//! Inputs are JSON text and tolerant about field spellings (profiles/hooks
//! pass instance parameters, the target, the receiver URL and the stored
//! handle under a few plausible key names; see the extractors below and
//! README.md for the contract this fixture defines). Provider HTTP failures
//! are returned as `{"status":"failed","error_category":…}` (IN9 categories)
//! so callers can record per-target failures; only malformed input and
//! unknown ops are guest errors. Keep results well under 1 MiB lifted.

wit_bindgen::generate!({
    path: "wit",
    world: "hooks-component",
});

use lid::hooks_component::host;
use serde_json::{Map, Value, json};

const SLUG: &str = "fixture-hooks";
const DEFAULT_BASE_URL: &str = "https://fixture.invalid";
const MESSAGE_TYPE: &str = "fixture.message";
const HUB_TYPE: &str = "fixture.hub_challenged";
const GENERATED_SECRET_MARKER: &str = "{{lid:generated-secret}}";
const VERIFY_TOKEN_MARKER: &str = "{{lid:verify-token}}";
const MAX_EVENTS: usize = 100;
const MAX_DETAIL_CHARS: usize = 512;

// ---------------------------------------------------------------------------
// Small JSON helpers (pure)
// ---------------------------------------------------------------------------

fn parse_input(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("input is not JSON: {e}"))
}

fn value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// An immediate string/number/bool field of an object.
fn str_field(v: &Value, keys: &[&str]) -> Option<String> {
    let obj = v.as_object()?;
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(value_to_string) {
            return Some(s);
        }
    }
    None
}

/// `str_field`, then the same keys inside nested container objects
/// (`parameters`, `params`, `instance`, `query`, …), depth-first. This is
/// what makes the ops tolerant of how the caller folds instance parameters,
/// the registration row, or handshake query params into the input envelope.
fn deep_str_field(v: &Value, keys: &[&str]) -> Option<String> {
    if let Some(s) = str_field(v, keys) {
        return Some(s);
    }
    let obj = v.as_object()?;
    for child in obj.values() {
        if child.is_object()
            && let Some(s) = deep_str_field(child, keys)
        {
            return Some(s);
        }
    }
    None
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

fn body_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Percent-encode one URL path segment (RFC 3986 unreserved kept).
fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Input extraction (pure)
// ---------------------------------------------------------------------------

fn extract_base_url(input: &Value) -> Result<String, String> {
    let raw = deep_str_field(
        input,
        &[
            "provider_base_url",
            "base_url",
            "api_base_url",
            "provider_url",
        ],
    )
    .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
    let raw = raw.trim().trim_end_matches('/');
    if !(raw.starts_with("https://") || raw.starts_with("http://")) {
        return Err(format!("provider base URL {raw:?} is not http(s)"));
    }
    Ok(raw.to_string())
}

fn extract_endpoint_url(input: &Value) -> Option<String> {
    deep_str_field(
        input,
        &[
            "endpoint_url",
            "delivery_url",
            "callback_url",
            "webhook_url",
            "receiver_url",
            "url",
            "endpoint",
        ],
    )
    .map(|u| u.trim().to_string())
    .filter(|u| !u.is_empty())
}

fn extract_target(input: &Value) -> String {
    // A structured target ({id|name|label}) first, then plain spellings.
    if let Some(t) = input.as_object().and_then(|o| o.get("target")) {
        if let Some(s) = value_to_string(t) {
            return s;
        }
        if let Some(s) = str_field(t, &["id", "name", "label", "value"]) {
            return s;
        }
    }
    deep_str_field(input, &["target_id", "target_name", "target", "channel"])
        .unwrap_or_else(|| "default".to_string())
}

/// The provider-side handle id for unregister/status: the stored handle this
/// component returned at register time, under its plausible spellings.
/// Lid's own instance/registration ids are deliberately not accepted here.
fn extract_handle_id(input: &Value) -> Option<String> {
    if let Some(s) = deep_str_field(
        input,
        &["provider_id", "webhook_id", "subscription_id", "handle_id"],
    ) {
        return Some(s);
    }
    if let Some(handle) = input
        .as_object()
        .and_then(|o| o.get("handle").or_else(|| o.get("provider_handle")))
    {
        if let Some(s) = value_to_string(handle) {
            return Some(s);
        }
        if let Some(s) = str_field(
            handle,
            &["id", "webhook_id", "subscription_id", "value", "name"],
        ) {
            return Some(s);
        }
    }
    // Flattened handle: a bare `id` alongside a target is the provider id
    // the caller stored from our register output.
    str_field(input, &["id"])
}

fn provider_id_from_response(resp: &Value) -> Option<String> {
    deep_str_field(resp, &["id", "webhook_id", "subscription_id"])
}

// ---------------------------------------------------------------------------
// Provider outcome mapping (pure)
// ---------------------------------------------------------------------------

/// IN9 mapped error categories for a provider HTTP status.
fn error_category(status: u16) -> &'static str {
    match status {
        401 | 403 => "permission_denied",
        404 => "not_found",
        400 | 409 | 422 => "validation_failed",
        429 => "rate_limited",
        _ => "provider_unavailable",
    }
}

fn failure_json(target: &str, status: Option<u16>, detail: &str) -> String {
    let mut out = Map::new();
    out.insert("status".into(), Value::String("failed".into()));
    out.insert("target".into(), Value::String(target.to_string()));
    if let Some(s) = status {
        out.insert(
            "error_category".into(),
            Value::String(error_category(s).into()),
        );
        out.insert("provider_status".into(), json!(s));
    } else {
        out.insert(
            "error_category".into(),
            Value::String("provider_unavailable".into()),
        );
    }
    out.insert(
        "detail".into(),
        Value::String(truncate_chars(detail, MAX_DETAIL_CHARS)),
    );
    Value::Object(out).to_string()
}

/// Normalise a provider webhook status word to a registration status.
fn registration_status(provider_status: Option<&str>) -> &'static str {
    match provider_status.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("pending") | Some("unverified") => "pending",
        Some("failed") | Some("error") | Some("disabled") | Some("paused") => "failed",
        _ => "installed",
    }
}

fn installed_json(target: &str, handle: Value) -> String {
    json!({"status": "installed", "target": target, "handle": handle}).to_string()
}

// ---------------------------------------------------------------------------
// HTTP plumbing (install-time ops only; the host enforces the allowlist,
// marker substitution and slot application)
// ---------------------------------------------------------------------------

fn http_json(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<(u16, Value), String> {
    let (status, _headers, bytes) = host::http_request(method, url, headers, body)?;
    let text = body_text(&bytes);
    let parsed = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
    Ok((status, parsed))
}

fn register_body(endpoint_url: &str, target: &str) -> Value {
    json!({
        "url": endpoint_url,
        "events": [MESSAGE_TYPE, HUB_TYPE],
        "target": target,
        "secret": GENERATED_SECRET_MARKER,
        "verify_token": VERIFY_TOKEN_MARKER,
    })
}

fn op_register(input: &Value) -> Result<String, String> {
    let base = extract_base_url(input)?;
    let endpoint = extract_endpoint_url(input).ok_or_else(|| {
        "register: an endpoint_url (the receiver URL Lid created) is required".to_string()
    })?;
    let target = extract_target(input);
    let url = format!("{base}/webhooks");
    let body = register_body(&endpoint, &target).to_string();
    let headers = vec![
        ("content-type".to_string(), "application/json".to_string()),
        ("x-fixture-target".to_string(), target.clone()),
    ];
    match http_json("POST", &url, &headers, body.as_bytes()) {
        Err(e) => Ok(failure_json(&target, None, &e)),
        Ok((status, resp)) if (200..300).contains(&status) => {
            let mut handle = Map::new();
            if let Some(id) = provider_id_from_response(&resp) {
                handle.insert("id".into(), Value::String(id.clone()));
                handle.insert("webhook_id".into(), Value::String(id));
            }
            handle.insert("target".into(), Value::String(target.clone()));
            handle.insert("url".into(), Value::String(endpoint));
            Ok(installed_json(&target, Value::Object(handle)))
        }
        Ok((status, resp)) => Ok(failure_json(&target, Some(status), &resp.to_string())),
    }
}

fn webhook_segment(input: &Value, target: &str) -> String {
    let raw = extract_handle_id(input).unwrap_or_else(|| target.to_string());
    encode_segment(&raw)
}

fn op_unregister(input: &Value) -> Result<String, String> {
    let base = extract_base_url(input)?;
    let target = extract_target(input);
    let segment = webhook_segment(input, &target);
    let url = format!("{base}/webhooks/{segment}");
    match http_json("DELETE", &url, &[], &[]) {
        Err(e) => Ok(failure_json(&target, None, &e)),
        Ok((status, _)) if (200..300).contains(&status) || status == 404 => {
            // IN9: unregistering a removed target is 404-tolerant.
            let mut out = json!({"status": "uninstalled", "target": target});
            if status == 404 {
                out["already_gone"] = Value::Bool(true);
            }
            Ok(out.to_string())
        }
        Ok((status, resp)) => Ok(failure_json(&target, Some(status), &resp.to_string())),
    }
}

fn op_status(input: &Value) -> Result<String, String> {
    let base = extract_base_url(input)?;
    let target = extract_target(input);
    let segment = webhook_segment(input, &target);
    let url = format!("{base}/webhooks/{segment}");
    match http_json("GET", &url, &[], &[]) {
        Err(e) => Ok(failure_json(&target, None, &e)),
        Ok((status, resp)) if (200..300).contains(&status) => {
            let provider_status = str_field(&resp, &["status", "state"]);
            let status = registration_status(provider_status.as_deref());
            let handle = if resp.is_object() {
                let mut h = Map::new();
                if let Some(id) = provider_id_from_response(&resp) {
                    h.insert("id".into(), Value::String(id));
                }
                h.insert("target".into(), Value::String(target.clone()));
                Value::Object(h)
            } else {
                json!({"id": segment, "target": target})
            };
            Ok(json!({"status": status, "target": target, "handle": handle}).to_string())
        }
        Ok((404, _)) => Ok(json!({"status": "missing", "target": target}).to_string()),
        Ok((status, resp)) => Ok(failure_json(&target, Some(status), &resp.to_string())),
    }
}

/// Normalise a provider target list (bare array, or an object holding one
/// under targets/channels/items) to [{id, name, label, title}], de-duplicated.
fn normalize_targets(resp: &Value) -> Vec<Value> {
    let items: Vec<&Value> = match resp {
        Value::Array(a) => a.iter().collect(),
        Value::Object(_) => ["targets", "channels", "items", "results"]
            .iter()
            .find_map(|k| resp.get(*k).and_then(Value::as_array))
            .map(|a| a.iter().collect())
            .unwrap_or_else(|| vec![resp]),
        _ => vec![],
    };
    let mut out: Vec<Value> = vec![];
    for item in items {
        let id = if let Some(s) = value_to_string(item) {
            Some(s)
        } else {
            str_field(item, &["id", "name", "value", "target", "label", "title"])
        };
        let Some(id) = id else { continue };
        if out.iter().any(|t| t["id"] == Value::String(id.clone())) {
            continue;
        }
        let label = str_field(item, &["label", "title", "name"]).unwrap_or_else(|| id.clone());
        out.push(json!({"id": id.clone(), "name": id, "label": label, "title": label}));
    }
    out
}

fn op_list_targets(input: &Value) -> Result<String, String> {
    let base = extract_base_url(input)?;
    let target = extract_target(input);
    let url = format!("{base}/targets");
    match http_json("GET", &url, &[], &[]) {
        Err(e) => Ok(failure_json(&target, None, &e)),
        Ok((status, resp)) if (200..300).contains(&status) => {
            let targets = normalize_targets(&resp);
            Ok(json!({"targets": targets}).to_string())
        }
        Ok((status, resp)) => Ok(failure_json(&target, Some(status), &resp.to_string())),
    }
}

// ---------------------------------------------------------------------------
// verify_challenge (hub-style, secret-equal hostcall)
// ---------------------------------------------------------------------------

const TOKEN_KEYS: &[&str] = &[
    "token",
    "verify_token",
    "hub_verify_token",
    "hub.verify_token",
    "verifyToken",
];
const CHALLENGE_KEYS: &[&str] = &["challenge", "hub_challenge", "hub.challenge"];

fn extract_challenge_candidate(input: &Value) -> (Option<String>, Option<String>, Option<String>) {
    if let Value::String(s) = input {
        return (Some(s.clone()), None, None);
    }
    let token = deep_str_field(input, TOKEN_KEYS);
    let challenge = deep_str_field(input, CHALLENGE_KEYS);
    let mode = deep_str_field(input, &["mode", "hub.mode", "hub_mode"]);
    (token, challenge, mode)
}

fn challenge_output(valid: bool, challenge: Option<String>, mode: Option<String>) -> String {
    let mut out = Map::new();
    out.insert("valid".into(), Value::Bool(valid));
    // Echo the challenge only on a match: a wrong token learns nothing.
    if valid {
        if let Some(c) = challenge {
            out.insert("challenge".into(), Value::String(c));
        }
        if let Some(m) = mode {
            out.insert("mode".into(), Value::String(m));
        }
    }
    Value::Object(out).to_string()
}

fn op_verify_challenge(input: &Value) -> Result<String, String> {
    let (candidate, challenge, mode) = extract_challenge_candidate(input);
    let valid = match candidate {
        Some(c) if !c.is_empty() => host::secret_equal(&c),
        _ => false,
    };
    Ok(challenge_output(valid, challenge, mode))
}

// ---------------------------------------------------------------------------
// verify (fixture HMAC scheme, hmac-verify hostcall)
// ---------------------------------------------------------------------------

const SIGNATURE_HEADERS: &[&str] = &[
    "x-fixture-signature",
    "x-hub-signature",
    "x-signature",
    "fixture-signature",
    "signature",
];

fn header_value(headers: &Value, names: &[&str]) -> Option<String> {
    match headers {
        Value::Object(map) => {
            for (k, v) in map {
                if names.iter().any(|n| k.eq_ignore_ascii_case(n))
                    && let Some(s) = value_to_string(v)
                {
                    return Some(s);
                }
            }
            None
        }
        Value::Array(pairs) => {
            for p in pairs {
                let (name, val) = match p {
                    Value::Array(pair) if pair.len() == 2 => (
                        pair[0].as_str().unwrap_or_default().to_string(),
                        value_to_string(&pair[1]),
                    ),
                    Value::Object(_) => (
                        str_field(p, &["name", "key"]).unwrap_or_default(),
                        str_field(p, &["value"]),
                    ),
                    _ => continue,
                };
                if names.iter().any(|n| name.eq_ignore_ascii_case(n))
                    && let Some(s) = val
                {
                    return Some(s);
                }
            }
            None
        }
        _ => None,
    }
}

/// (signature, message) from the tolerant input shapes: an object with
/// headers + a raw body field, or the legacy `"<hex>\n<body>"` string.
fn extract_signature_and_message(input: &Value) -> (Option<String>, String) {
    if let Value::String(s) = input {
        return match s.split_once('\n') {
            Some((sig, msg)) => (Some(sig.trim().to_string()), msg.to_string()),
            None => (None, s.clone()),
        };
    }
    let signature = input
        .as_object()
        .and_then(|o| o.get("headers"))
        .and_then(|h| header_value(h, SIGNATURE_HEADERS))
        .or_else(|| {
            deep_str_field(
                input,
                &[
                    "signature",
                    "signature_hex",
                    "signature-hex",
                    "x-fixture-signature",
                    "hmac",
                ],
            )
        });
    // The signed message is the raw body. A parsed body (object/array under
    // body/payload) is re-serialised as a fallback only.
    let message = ["raw_body", "body_text", "rawBody", "message"]
        .iter()
        .find_map(|k| str_field(input, &[*k]))
        .or_else(|| match input.as_object().and_then(|o| o.get("payload")) {
            Some(Value::String(s)) => Some(s.clone()),
            Some(v) => Some(v.to_string()),
            None => None,
        })
        .or_else(|| match input.as_object().and_then(|o| o.get("body")) {
            Some(Value::String(s)) => Some(s.clone()),
            Some(v) if !v.is_null() => Some(v.to_string()),
            _ => None,
        })
        .unwrap_or_default();
    (signature, message)
}

fn verify_output(valid: bool) -> String {
    json!({"valid": valid}).to_string()
}

fn op_verify(input: &Value) -> Result<String, String> {
    let (signature, message) = extract_signature_and_message(input);
    let valid = match signature {
        Some(sig) if !sig.trim().is_empty() => host::hmac_verify(&message, sig.trim()),
        _ => false,
    };
    Ok(verify_output(valid))
}

// ---------------------------------------------------------------------------
// transform (pure fan-out to fixture.message events)
// ---------------------------------------------------------------------------

fn sender_string(v: &Value) -> Option<String> {
    value_to_string(v).or_else(|| str_field(v, &["name", "username", "login", "id"]))
}

fn message_event(item: &Value, meta: &Value) -> Option<Value> {
    let text = match item {
        Value::String(s) if !s.trim().is_empty() => s.clone(),
        Value::Object(_) => str_field(item, &["text", "message", "body", "content", "note"])?,
        _ => return None,
    };
    if text.trim().is_empty() {
        return None;
    }
    let mut payload = Map::new();
    if let Some(id) = str_field(item, &["id", "message_id", "event_id", "uid"]) {
        payload.insert("id".into(), Value::String(id));
    }
    if let Some(channel) = str_field(item, &["channel", "recipient", "to", "room"]) {
        payload.insert("channel".into(), Value::String(channel));
    }
    payload.insert("text".into(), Value::String(text));
    let sender = item
        .as_object()
        .and_then(|o| {
            o.get("sender")
                .or_else(|| o.get("author"))
                .or_else(|| o.get("from"))
        })
        .and_then(sender_string);
    if let Some(sender) = sender {
        payload.insert("sender".into(), Value::String(sender));
    }
    if let Some(delivery_id) = deep_str_field(meta, &["delivery_id", "deliveryId", "id"]) {
        payload.insert("delivery_id".into(), Value::String(delivery_id));
    }
    let received_at = str_field(
        item,
        &["received_at", "timestamp", "ts", "time", "created_at"],
    )
    .or_else(|| deep_str_field(meta, &["received_at", "receivedAt", "timestamp"]));
    if let Some(r) = received_at {
        payload.insert("received_at".into(), Value::String(r));
    }
    Some(json!({"type": MESSAGE_TYPE, "payload": Value::Object(payload)}))
}

fn transform_value(input: &Value) -> Result<Value, String> {
    let meta = input
        .as_object()
        .and_then(|o| o.get("meta"))
        .cloned()
        .unwrap_or(Value::Null);
    let payload_owned: Value = input
        .as_object()
        .and_then(|o| o.get("payload"))
        .cloned()
        .unwrap_or_else(|| input.clone());
    // A raw-body string payload is parsed as JSON (an unparseable payload is
    // a failed firing at the host, IN7).
    let payload: Value = match &payload_owned {
        Value::String(s) => serde_json::from_str::<Value>(s.trim())
            .map_err(|e| format!("transform: payload is not JSON: {e}"))?,
        other => other.clone(),
    };
    let items: Vec<Value> = match &payload {
        Value::Array(a) => a.clone(),
        Value::Object(m) => ["messages", "events", "items"]
            .iter()
            .find_map(|k| m.get(*k).and_then(Value::as_array))
            .cloned()
            .unwrap_or_else(|| vec![payload.clone()]),
        _ => return Err("transform: payload must be a JSON object or array".into()),
    };
    let mut events: Vec<Value> = vec![];
    for item in &items {
        if events.len() >= MAX_EVENTS {
            break;
        }
        if let Some(event) = message_event(item, &meta) {
            events.push(event);
        }
    }
    if events.is_empty() {
        return Err("transform: payload has no message text".into());
    }
    Ok(json!({"events": events}))
}

fn op_transform(input: &Value) -> Result<String, String> {
    let out = transform_value(input)?;
    Ok(out.to_string())
}

// ---------------------------------------------------------------------------
// Guest surface
// ---------------------------------------------------------------------------

struct FixtureHooks;

impl Guest for FixtureHooks {
    fn metadata() -> String {
        json!({
            "slug": SLUG,
            "ops": [
                "register",
                "unregister",
                "status",
                "list_targets",
                "verify",
                "verify_challenge",
                "transform",
            ],
        })
        .to_string()
    }

    fn invoke(op: String, input: String) -> Result<String, String> {
        let op_norm = op.trim().replace('-', "_");
        if op_norm == "transform" {
            // Pure: parse and fan out without touching any hostcall.
            let value = parse_input(&input)?;
            return op_transform(&value);
        }
        let value = parse_input(&input)?;
        match op_norm.as_str() {
            "register" => op_register(&value),
            "unregister" => op_unregister(&value),
            "status" => op_status(&value),
            "list_targets" => op_list_targets(&value),
            "verify" => op_verify(&value),
            "verify_challenge" => op_verify_challenge(&value),
            other => Err(format!("unknown op {other}")),
        }
    }
}

export!(FixtureHooks);

// ---------------------------------------------------------------------------
// Tests (pure logic; the engine-level behaviour is exercised end-to-end by
// the engine-tests crate against a stub provider, see README.md)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn base_url_defaults_and_trims() {
        assert_eq!(
            extract_base_url(&json!({})).unwrap(),
            "https://fixture.invalid"
        );
        assert_eq!(
            extract_base_url(&v(
                r#"{"parameters":{"provider_base_url":"https://example.test/"}}"#
            ))
            .unwrap(),
            "https://example.test"
        );
        assert!(extract_base_url(&v(r#"{"provider_base_url":"ftp://x.test"}"#)).is_err());
    }

    #[test]
    fn endpoint_and_target_extraction() {
        let input = v(
            r#"{"instance":{"parameters":{"target":"alerts"}},"registration":{"url":"https://lid.test/deliver/1"}}"#,
        );
        // `url` nested under registration is found after the explicit keys.
        assert_eq!(
            extract_endpoint_url(&input).unwrap(),
            "https://lid.test/deliver/1"
        );
        assert_eq!(extract_target(&input), "alerts");
        assert_eq!(extract_target(&json!({})), "default");
        let structured = v(r#"{"target":{"id":"general"}}"#);
        assert_eq!(extract_target(&structured), "general");
    }

    #[test]
    fn handle_id_extraction() {
        assert_eq!(
            extract_handle_id(&v(r#"{"handle":{"id":"wh_9"}}"#)).unwrap(),
            "wh_9"
        );
        assert_eq!(
            extract_handle_id(&v(r#"{"handle":"wh_7"}"#)).unwrap(),
            "wh_7"
        );
        assert_eq!(
            extract_handle_id(&v(r#"{"webhook_id":"wh_3"}"#)).unwrap(),
            "wh_3"
        );
        // Lid ids alone do not become a provider handle.
        assert_eq!(
            extract_handle_id(&v(r#"{"instance_id":"i1","registration_id":"r1"}"#)),
            None
        );
    }

    #[test]
    fn register_body_carries_markers_and_events() {
        let body = register_body("https://lid.test/d", "alerts");
        assert_eq!(body["url"], "https://lid.test/d");
        assert_eq!(body["secret"], "{{lid:generated-secret}}");
        assert_eq!(body["verify_token"], "{{lid:verify-token}}");
        assert_eq!(body["events"][0], "fixture.message");
        assert_eq!(body["events"][1], "fixture.hub_challenged");
    }

    #[test]
    fn error_categories_follow_in9() {
        assert_eq!(error_category(403), "permission_denied");
        assert_eq!(error_category(401), "permission_denied");
        assert_eq!(error_category(404), "not_found");
        assert_eq!(error_category(422), "validation_failed");
        assert_eq!(error_category(400), "validation_failed");
        assert_eq!(error_category(429), "rate_limited");
        assert_eq!(error_category(502), "provider_unavailable");
        let f: Value = v(&failure_json("t", Some(429), "slow down"));
        assert_eq!(f["status"], "failed");
        assert_eq!(f["error_category"], "rate_limited");
        assert_eq!(f["provider_status"], 429);
        let long = "x".repeat(600);
        let f: Value = v(&failure_json("t", None, &long));
        assert!(f["detail"].as_str().unwrap().chars().count() <= 513);
        assert_eq!(f["error_category"], "provider_unavailable");
    }

    #[test]
    fn registration_status_mapping() {
        assert_eq!(registration_status(Some("active")), "installed");
        assert_eq!(registration_status(Some("pending")), "pending");
        assert_eq!(registration_status(Some("DISABLED")), "failed");
        assert_eq!(registration_status(None), "installed");
    }

    #[test]
    fn segment_encoding() {
        assert_eq!(encode_segment("wh_1"), "wh_1");
        assert_eq!(encode_segment("a/b c"), "a%2Fb%20c");
    }

    #[test]
    fn targets_normalisation() {
        let resp = v(
            r#"{"targets":[{"id":"general","title":"General"},{"name":"alerts"},{"id":"general","label":"Dup"}]}"#,
        );
        let out = normalize_targets(&resp);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["id"], "general");
        assert_eq!(out[0]["label"], "General");
        assert_eq!(out[1]["id"], "alerts");
        let bare = v(r#"["one","two"]"#);
        assert_eq!(normalize_targets(&bare).len(), 2);
    }

    #[test]
    fn challenge_extraction_hub_keys() {
        let input = v(
            r#"{"query":{"hub.verify_token":"tok","hub.challenge":"ch42","hub.mode":"subscribe"}}"#,
        );
        let (token, challenge, mode) = extract_challenge_candidate(&input);
        assert_eq!(token.as_deref(), Some("tok"));
        assert_eq!(challenge.as_deref(), Some("ch42"));
        assert_eq!(mode.as_deref(), Some("subscribe"));
        let (token, _, _) = extract_challenge_candidate(&Value::String("plain".into()));
        assert_eq!(token.as_deref(), Some("plain"));
    }

    #[test]
    fn challenge_output_echoes_only_when_valid() {
        let good: Value = v(&challenge_output(true, Some("ch".into()), None));
        assert_eq!(good["valid"], true);
        assert_eq!(good["challenge"], "ch");
        let bad: Value = v(&challenge_output(false, Some("ch".into()), None));
        assert_eq!(bad["valid"], false);
        assert!(bad.get("challenge").is_none());
    }

    #[test]
    fn signature_extraction_headers_and_legacy() {
        let input = v(r#"{"raw_body":"hello","headers":{"X-Fixture-Signature":"sha256=ab12"}}"#);
        let (sig, msg) = extract_signature_and_message(&input);
        assert_eq!(sig.as_deref(), Some("sha256=ab12"));
        assert_eq!(msg, "hello");

        let input = v(r#"{"body":"raw","headers":[["x-fixture-signature","beef"]]}"#);
        let (sig, msg) = extract_signature_and_message(&input);
        assert_eq!(sig.as_deref(), Some("beef"));
        assert_eq!(msg, "raw");

        let (sig, msg) = extract_signature_and_message(&Value::String("cafe\npayload".into()));
        assert_eq!(sig.as_deref(), Some("cafe"));
        assert_eq!(msg, "payload");
    }

    #[test]
    fn transform_single_message_with_meta() {
        let input = v(
            r#"{"meta":{"delivery_id":"d1","received_at":"2027-01-01T00:00:00Z"},"payload":{"id":"m1","channel":"general","text":"hi","sender":"alice"}}"#,
        );
        let out = transform_value(&input).unwrap();
        assert_eq!(out["events"].as_array().unwrap().len(), 1);
        let ev = &out["events"][0];
        assert_eq!(ev["type"], "fixture.message");
        assert_eq!(ev["payload"]["text"], "hi");
        assert_eq!(ev["payload"]["sender"], "alice");
        assert_eq!(ev["payload"]["delivery_id"], "d1");
        assert_eq!(ev["payload"]["received_at"], "2027-01-01T00:00:00Z");
    }

    #[test]
    fn transform_fans_out_a_batch() {
        let input = v(
            r#"{"payload":{"messages":[{"text":"one"},{"message":"two","sender":{"name":"bob"}},{"note":""},{"text":"three"}]}}"#,
        );
        let out = transform_value(&input).unwrap();
        let events = out["events"].as_array().unwrap();
        // The empty-text element is skipped; the rest fan out in order.
        assert_eq!(events.len(), 3);
        assert_eq!(events[1]["payload"]["text"], "two");
        assert_eq!(events[1]["payload"]["sender"], "bob");
    }

    #[test]
    fn transform_accepts_raw_string_and_direct_payloads() {
        let raw = v(r#"{"meta":{},"payload":"{\"text\":\"raw\"}"}"#);
        assert_eq!(
            transform_value(&raw).unwrap()["events"][0]["payload"]["text"],
            "raw"
        );
        let direct = v(r#"{"text":"direct"}"#);
        assert_eq!(
            transform_value(&direct).unwrap()["events"][0]["payload"]["text"],
            "direct"
        );
        let array = v(r#"[{"text":"a"},{"text":"b"}]"#);
        assert_eq!(
            transform_value(&array).unwrap()["events"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn transform_rejects_unusable_payloads() {
        assert!(transform_value(&v(r#"{"payload":{"id":"x"}}"#)).is_err());
        assert!(transform_value(&v(r#"{"payload":"not json"}"#)).is_err());
        assert!(transform_value(&v(r#"{"payload":42}"#)).is_err());
        assert!(transform_value(&v(r#"{"payload":{"messages":[]}}"#)).is_err());
    }

    #[test]
    fn transform_caps_events_at_100() {
        let messages: Vec<Value> = (0..150).map(|i| json!({"text": format!("m{i}")})).collect();
        let input = json!({"payload": {"messages": messages}});
        let out = transform_value(&input).unwrap();
        assert_eq!(out["events"].as_array().unwrap().len(), 100);
    }

    #[test]
    fn metadata_shape() {
        let m: Value = v(&FixtureHooks::metadata());
        assert_eq!(m["slug"], "fixture-hooks");
        let ops: Vec<&str> = m["ops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o.as_str().unwrap())
            .collect();
        assert_eq!(ops.len(), 7);
        assert!(ops.contains(&"transform"));
        assert!(ops.contains(&"list_targets"));
    }

    #[test]
    fn verify_output_shape() {
        assert_eq!(verify_output(true), r#"{"valid":true}"#);
        assert_eq!(verify_output(false), r#"{"valid":false}"#);
    }
}
