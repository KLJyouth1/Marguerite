//! Session-scoped, in-memory device grants. Restarting the gateway closes every grant.
use std::sync::{Arc, Mutex};

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    routing::post,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{auth, run_registry, GatewayState};
use crate::node::{NodeRegistry, NodeScope};

type PhoneState = (Arc<GatewayState>, Arc<Mutex<NodeRegistry>>);
type Reply = Result<([(header::HeaderName, &'static str); 1], Json<Value>), StatusCode>;
fn reply(value: Value) -> Reply {
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(value)))
}
fn bearer(headers: &HeaderMap) -> Result<&str, StatusCode> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|s| !s.is_empty())
        .ok_or(StatusCode::UNAUTHORIZED)
}
#[derive(Deserialize)]
struct Session {
    session: String,
}

async fn issue(
    State((gateway, ledger)): State<PhoneState>,
    headers: HeaderMap,
    Json(input): Json<Session>,
) -> Reply {
    if !auth::verify(bearer(&headers)?, &gateway.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let session = input.session.trim();
    if session.is_empty() || session.len() > 256 {
        return Err(StatusCode::BAD_REQUEST);
    }
    run_registry::ensure_installed(Some(&Arc::new(gateway.bus.clone())));
    let mut registry = ledger.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let now = chrono::Utc::now().timestamp_millis();
    registry
        .pairings
        .retain(|p| !p.redeemed && p.expires_ms > now);
    let code = registry
        .issue_pairing(session, now)
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    reply(json!({"code": code}))
}
async fn redeem(State((_, ledger)): State<PhoneState>, headers: HeaderMap) -> Reply {
    let mut registry = ledger.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    // Empty presented label preserves the session selected by the desktop owner.
    let code = bearer(&headers)?;
    if code.len() != crate::node::PAIRING_CODE_LEN {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let grant = registry
        .redeem(code, "", chrono::Utc::now().timestamp_millis())
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    reply(json!({"token": grant.token_plain}))
}
async fn progress(State((_, ledger)): State<PhoneState>, headers: HeaderMap) -> Reply {
    let mut registry = ledger.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let device = registry
        .authorize(
            bearer(&headers)?,
            NodeScope::Observe,
            chrono::Utc::now().timestamp_millis(),
        )
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let progress = run_registry::snapshot(&device.label).and_then(|snapshot| {
        let kind = snapshot["lastKind"]
            .as_str()
            .filter(|kind| !kind.is_empty())?;
        let state = match kind {
            "status" | "error" | "done" => snapshot["terminal"].as_str().unwrap_or(kind),
            _ => kind,
        };
        Some(json!({
            "step": snapshot["step"], "total": snapshot["stepsTotal"],
            "percent": snapshot["percent"], "state": state,
        }))
    });
    reply(json!({"progress": progress}))
}
async fn revoke(State((_, ledger)): State<PhoneState>, headers: HeaderMap) -> Reply {
    let mut registry = ledger.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let now = chrono::Utc::now().timestamp_millis();
    let device = registry
        .authorize(bearer(&headers)?, NodeScope::Observe, now)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    if !registry.revoke(&device.id, now) {
        return Err(StatusCode::CONFLICT);
    }
    reply(json!({"revoked": true}))
}
async fn close(
    State((gateway, ledger)): State<PhoneState>,
    headers: HeaderMap,
    Json(input): Json<Session>,
) -> Reply {
    if !auth::verify(bearer(&headers)?, &gateway.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let mut registry = ledger.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    registry.pairings.retain(|p| p.label != input.session);
    let ids: Vec<_> = registry
        .devices()
        .iter()
        .filter(|d| !d.revoked && d.label == input.session)
        .map(|d| d.id.clone())
        .collect();
    let now = chrono::Utc::now().timestamp_millis();
    let revoked = ids.iter().filter(|id| registry.revoke(id, now)).count();
    reply(json!({"revoked": revoked}))
}
pub(super) fn routes(gateway: Arc<GatewayState>) -> Router<Arc<GatewayState>> {
    Router::new()
        .route(
            "/phone",
            axum::routing::get(|| async { axum::response::Html(include_str!("phone.html")) }),
        )
        .route(
            "/phone.js",
            axum::routing::get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/javascript")],
                    include_str!("phone.js"),
                )
            }),
        )
        .route("/api/phone/close", post(close))
        .route("/api/phone/issue", post(issue))
        .route("/api/phone/redeem", post(redeem))
        .route("/api/phone/progress", post(progress))
        .route("/api/phone/revoke", post(revoke))
        .with_state((gateway, Arc::new(Mutex::new(NodeRegistry::default()))))
}
