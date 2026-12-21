//! Local development sign-in (`corvid serve --dev-sign-in`), as axum
//! handlers over `corvid_runtime::sign_in::dev`, where the page, the
//! checks and the sign-in are, once for both servers. Each handler reads
//! the request's parts and turns the answer into its response, adding
//! nothing.

use std::sync::Arc;

use axum::extract::{Form, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::Response;
use corvid_runtime::sign_in::dev;

use super::context::AuthContext;

pub use corvid_runtime::sign_in::dev::{kept_where, refusal, DEV_SIGN_IN_PATH};

pub(super) use corvid_runtime::sign_in::dev::is_this_computer;

fn text(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// `GET /auth/dev`: the page. Reached with `?next=`, it keeps the page
/// to return to once signed in, as a provider's login does.
pub(super) async fn page(
    State(ctx): State<Arc<AuthContext>>,
    Query(query): Query<super::routes::ReturnQuery>,
    headers: HeaderMap,
) -> Response {
    super::routes::response(dev::page(&ctx, query.next.as_deref(), text(&headers, header::HOST), text(&headers, header::ORIGIN)))
}

/// `POST /auth/dev`: make the named local user, give it exactly the
/// ticked roles, and sign it in with the session a provider sign-in
/// gives.
pub(super) async fn sign_in(
    State(ctx): State<Arc<AuthContext>>,
    headers: HeaderMap,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let signed_in = dev::sign_in(
        &ctx,
        text(&headers, header::HOST),
        text(&headers, header::ORIGIN),
        text(&headers, header::COOKIE),
        &fields,
    );
    if let Some(said) = signed_in.said {
        eprintln!("corvid serve: {said}");
    }
    super::routes::response(signed_in.answer)
}
