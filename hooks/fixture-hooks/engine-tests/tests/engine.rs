//! Engine-level tests for the fixture hooks component: the real built
//! `dist/hooks.wasm` run through lid-extensions' `HooksHost` (EX8) against a
//! wiremock stub of the fake provider — the same pattern as
//! lid-extensions' own `tests/hooks.rs` synthetic guest, against the real
//! component. Build the wasm first (`../build.sh`); override its path with
//! `FIXTURE_HOOKS_WASM`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use lid_extensions::{
    secrets::Secret,
    typehost::{
        engine::Limits,
        hooks_engine::HooksHost,
        hostcall::HttpPolicy,
        wire::{HooksHostContext, HooksOp},
    },
};
use serde_json::{Value, json};
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SLUG: &str = "fixture-hooks";
const SLOT_SECRET: &str = "slot-secret-value";
const MARKER_SECRET: &str = "marker-secret-value";
const SIGNING_SECRET: &str = "fixture-signing-secret";
const VERIFY_TOKEN: &str = "hub-token-value";

fn wasm_bytes() -> Vec<u8> {
    let path = std::env::var("FIXTURE_HOOKS_WASM")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist/hooks.wasm"));
    std::fs::read(&path).unwrap_or_else(|e| {
        panic!(
            "reading the built component at {} ({e}); run ../build.sh first",
            path.display()
        )
    })
}

fn ctx(op: HooksOp) -> HooksHostContext {
    HooksHostContext {
        op: op.as_str().to_string(),
        allowed_hosts: vec!["fixture.invalid".into()],
        verification_secret: None,
        registration_secret: None,
        slot_secret: None,
        slot_type: None,
        verification_key: None,
    }
}

fn host_with_upstream(upstream: url::Url) -> Arc<HooksHost> {
    let mut ups = HashMap::new();
    ups.insert("fixture.invalid".to_string(), upstream);
    Arc::new(HooksHost::new(Limits::default(), Arc::new(HttpPolicy::new(ups))).unwrap())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn invoke(
    host: &HooksHost,
    bytes: &[u8],
    op: HooksOp,
    input: &Value,
    ctx: HooksHostContext,
) -> Value {
    let out = host
        .invoke_component(SLUG, "1.0.0", bytes, op, input, ctx)
        .await
        .expect("the component call succeeds");
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("output is not JSON ({e}): {out}"))
}

fn register_input() -> Value {
    json!({
        "provider_base_url": "https://fixture.invalid",
        "endpoint_url": "https://lid.test/v1/source-deliveries/inst1/reg1",
        "target": "general",
    })
}

#[tokio::test]
async fn register_creates_webhook_with_host_side_secrets() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/webhooks"))
        .and(header("authorization", format!("Bearer {SLOT_SECRET}")))
        .and(header("x-fixture-target", "general"))
        .and(body_json(json!({
            "url": "https://lid.test/v1/source-deliveries/inst1/reg1",
            "events": ["fixture.message", "fixture.hub_challenged"],
            "target": "general",
            "secret": MARKER_SECRET,
            "verify_token": MARKER_SECRET,
        })))
        .respond_with(
            ResponseTemplate::new(201).set_body_string(r#"{"id":"wh_123","status":"active"}"#),
        )
        .mount(&server)
        .await;
    let host = host_with_upstream(server.uri().parse().unwrap());
    let mut c = ctx(HooksOp::Register);
    c.slot_secret = Some(Secret::new(SLOT_SECRET));
    c.registration_secret = Some(Secret::new(MARKER_SECRET));
    let out = invoke(
        &host,
        &wasm_bytes(),
        HooksOp::Register,
        &register_input(),
        c,
    )
    .await;
    assert_eq!(out["status"], "installed");
    assert_eq!(out["handle"]["id"], "wh_123");
    assert_eq!(out["handle"]["target"], "general");
    let text = out.to_string();
    assert!(!text.contains(SLOT_SECRET), "slot secret leaked: {text}");
    assert!(
        !text.contains(MARKER_SECRET),
        "marker secret leaked: {text}"
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn register_maps_provider_errors_to_categories() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/webhooks"))
        .respond_with(ResponseTemplate::new(403).set_body_string(r#"{"error":"not an admin"}"#))
        .mount(&server)
        .await;
    let host = host_with_upstream(server.uri().parse().unwrap());
    let mut c = ctx(HooksOp::Register);
    c.slot_secret = Some(Secret::new(SLOT_SECRET));
    // The register body carries the generated-secret/verify-token markers;
    // without a registration secret the host refuses to send it at all.
    c.registration_secret = Some(Secret::new(MARKER_SECRET));
    let out = invoke(
        &host,
        &wasm_bytes(),
        HooksOp::Register,
        &register_input(),
        c,
    )
    .await;
    assert_eq!(out["status"], "failed");
    assert_eq!(out["error_category"], "permission_denied");
    assert_eq!(out["provider_status"], 403);
}

#[tokio::test]
async fn status_and_unregister_round_trip_and_404_tolerance() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/webhooks/wh_123"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(r#"{"id":"wh_123","status":"active"}"#),
        )
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/webhooks/wh_123"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/webhooks/wh_gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let host = host_with_upstream(server.uri().parse().unwrap());
    let bytes = wasm_bytes();

    let out = invoke(
        &host,
        &bytes,
        HooksOp::Status,
        &json!({"handle": {"id": "wh_123"}}),
        ctx(HooksOp::Status),
    )
    .await;
    assert_eq!(out["status"], "installed");
    assert_eq!(out["handle"]["id"], "wh_123");

    let out = invoke(
        &host,
        &bytes,
        HooksOp::Unregister,
        &json!({"handle": {"id": "wh_123"}}),
        ctx(HooksOp::Unregister),
    )
    .await;
    assert_eq!(out["status"], "uninstalled");

    let out = invoke(
        &host,
        &bytes,
        HooksOp::Unregister,
        &json!({"handle": {"id": "wh_gone"}}),
        ctx(HooksOp::Unregister),
    )
    .await;
    assert_eq!(out["status"], "uninstalled");
    assert_eq!(out["already_gone"], true);
}

#[tokio::test]
async fn status_reports_missing_on_404() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/webhooks/wh_nope"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let host = host_with_upstream(server.uri().parse().unwrap());
    let out = invoke(
        &host,
        &wasm_bytes(),
        HooksOp::Status,
        &json!({"webhook_id": "wh_nope"}),
        ctx(HooksOp::Status),
    )
    .await;
    assert_eq!(out["status"], "missing");
}

#[tokio::test]
async fn list_targets_reads_the_fake_provider() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/targets"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"targets":[{"id":"general","title":"General"},{"id":"alerts","label":"Alerts"}]}"#,
        ))
        .mount(&server)
        .await;
    let host = host_with_upstream(server.uri().parse().unwrap());
    let out = invoke(
        &host,
        &wasm_bytes(),
        HooksOp::ListTargets,
        &json!({}),
        ctx(HooksOp::ListTargets),
    )
    .await;
    let targets = out["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0]["id"], "general");
    assert_eq!(targets[1]["label"], "Alerts");
}

#[tokio::test]
async fn verify_checks_fixture_hmac_via_hostcall() {
    let host = host_with_upstream("http://127.0.0.1:1".parse().unwrap());
    let bytes = wasm_bytes();
    let body = r#"{"text":"hello"}"#;
    let mac = ring::hmac::sign(
        &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, SIGNING_SECRET.as_bytes()),
        body.as_bytes(),
    );
    let mut good = ctx(HooksOp::Verify);
    good.verification_secret = Some(Secret::new(SIGNING_SECRET));
    let input = json!({
        "raw_body": body,
        "headers": {"X-Fixture-Signature": format!("sha256={}", hex(mac.as_ref()))},
    });
    let out = invoke(&host, &bytes, HooksOp::Verify, &input, good).await;
    assert_eq!(out, json!({"valid": true}));

    let mut bad = ctx(HooksOp::Verify);
    bad.verification_secret = Some(Secret::new(SIGNING_SECRET));
    let input = json!({
        "raw_body": body,
        "headers": {"x-fixture-signature": "00".repeat(32)},
    });
    let out = invoke(&host, &bytes, HooksOp::Verify, &input, bad).await;
    assert_eq!(out, json!({"valid": false}));
}

#[tokio::test]
async fn verify_challenge_matches_hub_token_via_secret_equal() {
    let host = host_with_upstream("http://127.0.0.1:1".parse().unwrap());
    let bytes = wasm_bytes();

    let mut c = ctx(HooksOp::VerifyChallenge);
    c.verification_secret = Some(Secret::new(VERIFY_TOKEN));
    let input = json!({
        "hub.mode": "subscribe",
        "hub.verify_token": VERIFY_TOKEN,
        "hub.challenge": "ch42",
    });
    let out = invoke(&host, &bytes, HooksOp::VerifyChallenge, &input, c).await;
    assert_eq!(out["valid"], true);
    assert_eq!(out["challenge"], "ch42");

    let mut c = ctx(HooksOp::VerifyChallenge);
    c.verification_secret = Some(Secret::new(VERIFY_TOKEN));
    let input = json!({
        "query": {"hub.verify_token": "wrong", "hub.challenge": "ch42"},
    });
    let out = invoke(&host, &bytes, HooksOp::VerifyChallenge, &input, c).await;
    assert_eq!(out["valid"], false);
    assert!(
        out.get("challenge").is_none(),
        "challenge must not echo: {out}"
    );
}

#[tokio::test]
async fn transform_fans_out_purely() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("should-not-be-called"))
        .mount(&server)
        .await;
    let host = host_with_upstream(server.uri().parse().unwrap());
    // Even with secrets present, transform gets no http/secret access.
    let mut c = ctx(HooksOp::Transform);
    c.slot_secret = Some(Secret::new(SLOT_SECRET));
    c.verification_secret = Some(Secret::new(SIGNING_SECRET));
    let input = json!({
        "meta": {"source_event": "message", "delivery_id": "d7", "received_at": "2027-01-01T00:00:00Z"},
        "payload": {"messages": [
            {"id": "m1", "channel": "general", "text": "one", "sender": "alice"},
            {"id": "m2", "text": "two"},
        ]},
    });
    let out = invoke(&host, &wasm_bytes(), HooksOp::Transform, &input, c).await;
    let events = out["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["type"], "fixture.message");
    assert_eq!(events[0]["payload"]["text"], "one");
    assert_eq!(events[0]["payload"]["delivery_id"], "d7");
    assert_eq!(events[1]["payload"]["text"], "two");
    assert!(server.received_requests().await.unwrap().is_empty());
}
