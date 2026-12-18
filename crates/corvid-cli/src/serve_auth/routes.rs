//! The login HTTP surface of `corvid serve` (slice 52e): the four
//! `/auth/...` routes an `identity` block implies, as axum handlers over
//! the sign-in answers in `corvid_runtime::sign_in::answers` (native
//! callers NC-3a). The decisions, and the strict order the callback runs
//! in, are there; each handler here reads the request's parts and turns
//! the answer into its response, adding nothing.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use corvid_runtime::sign_in::answers::{self, CallbackQuery, SignInAnswer, SignInBody};

use super::context::AuthContext;

pub(super) use corvid_runtime::sign_in::answers::{issue_session, now_ms};

/// The `/auth/...` router. Finalised with the `AuthContext` state and
/// merged into the main serve app.
pub fn auth_router() -> Router<Arc<AuthContext>> {
    Router::new()
        .route("/auth/:provider/login", get(login))
        .route("/auth/:provider/callback", get(callback))
        .route("/auth/logout", post(logout))
        .route("/auth/session", get(session))
        // Answered only under `corvid serve --dev-sign-in`.
        .route(super::dev_sign_in::DEV_SIGN_IN_PATH, get(super::dev_sign_in::page).post(super::dev_sign_in::sign_in))
}

/// `GET /auth/{provider}/login`, with `next`, the page to return to
/// once signed in.
async fn login(
    State(ctx): State<Arc<AuthContext>>,
    Path(provider): Path<String>,
    Query(query): Query<ReturnQuery>,
    headers: HeaderMap,
) -> Response {
    let next = query.next.as_deref();
    // Under `--dev-sign-in`, a provider with no credentials is the
    // development sign-in page, so an app's own sign-in link works.
    if ctx.dev_sign_in.as_ref().is_some_and(|dev| dev.providers.contains(&provider)) {
        return response(answers::remembering_return(&ctx, SignInAnswer::redirect(super::dev_sign_in::DEV_SIGN_IN_PATH), next));
    }
    response(answers::remembering_return(&ctx, answers::login(&ctx, &provider, host(&headers)), next))
}

/// The page a sign-in started from, `?next=/orders/7`.
#[derive(Debug, Default, serde::Deserialize)]
pub(super) struct ReturnQuery {
    pub(super) next: Option<String>,
}

/// `GET /auth/{provider}/callback`. The callback blocks on the database
/// and the provider, and `reqwest`'s blocking client cannot run inside a
/// Tokio context, so it runs off the async executor.
async fn callback(
    State(ctx): State<Arc<AuthContext>>,
    Path(provider): Path<String>,
    Query(query): Query<CallbackQuery>,
    headers: HeaderMap,
) -> Response {
    let host = host(&headers).map(str::to_string);
    let cookie = cookie_header(&headers).map(str::to_string);
    match tokio::task::spawn_blocking(move || answers::callback(&ctx, &provider, query, host.as_deref(), cookie.as_deref())).await {
        Ok(answer) => response(answer),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "login error").into_response(),
    }
}

/// `POST /auth/logout`.
async fn logout(State(ctx): State<Arc<AuthContext>>, headers: HeaderMap) -> Response {
    response(answers::logout(&ctx, cookie_header(&headers)))
}

/// `GET /auth/session`.
async fn session(State(ctx): State<Arc<AuthContext>>, headers: HeaderMap) -> Response {
    response(answers::session(&ctx, cookie_header(&headers)))
}

/// The answer to a completed sign-in, for the development sign-in page:
/// back to the page kept while the person signed in, when there is one.
pub(super) fn signed_in_response(ctx: &AuthContext, login: &answers::LoginSession, headers: &HeaderMap) -> Response {
    response(answers::signed_in(ctx, login, cookie_header(headers)))
}

fn host(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::HOST).and_then(|value| value.to_str().ok())
}

fn cookie_header(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::COOKIE).and_then(|value| value.to_str().ok())
}

/// A sign-in answer as axum's response: its status, its `Location`, each
/// cookie as its own `Set-Cookie`, and its body.
fn response(answer: SignInAnswer) -> Response {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut response = match answer.body {
        SignInBody::Empty => status.into_response(),
        SignInBody::Text(text) => (status, text.into_owned()).into_response(),
        SignInBody::Json(value) => (status, Json(value)).into_response(),
        SignInBody::Html(page) => (status, axum::response::Html(page)).into_response(),
    };
    if let Some(location) = answer.location {
        match header::HeaderValue::from_str(&location) {
            Ok(value) => {
                response.headers_mut().insert(header::LOCATION, value);
            }
            Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "login error").into_response(),
        }
    }
    for cookie in answer.set_cookies {
        match header::HeaderValue::from_str(&cookie) {
            Ok(value) => {
                response.headers_mut().append(header::SET_COOKIE, value);
            }
            Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "login error").into_response(),
        }
    }
    response
}
