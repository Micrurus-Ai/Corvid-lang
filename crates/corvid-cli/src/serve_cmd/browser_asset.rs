use axum::body::Bytes;
use axum::extract::RawQuery;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::routing::MethodRouter;
use sha2::{Digest, Sha256};
use std::sync::Arc;

use super::ServeState;

// Corvid's own look for a page is `corvid_runtime::page_look`, which every
// Corvid server sends; it is served here beside the scripts.
pub(super) use corvid_runtime::page_look::{with_the_look_it_declares, LOOK_CSS, LOOK_NAME};

#[derive(Default)]
pub(super) struct PageScripts {
    pub(super) events: Option<String>,
    pub(super) action_forms: Option<String>,
    pub(super) quantity: Option<String>,
}

impl PageScripts {
    pub(super) fn tag(name: &str, bytes: &[u8]) -> String {
        corvid_runtime::page_forms::script_tag(name, bytes)
    }

    pub(super) fn attach(&self, document: &mut String) {
        self.attach_handlers(document);
        self.attach_forms_script(document);
    }

    /// The script fills a form's CSRF field and words its own check. Which
    /// pages get it, and where, is the one rule a built server follows too.
    pub(super) fn attach_forms_script(&self, document: &mut String) {
        if let Some(tag) = &self.action_forms {
            corvid_runtime::page_forms::attach_forms_script(document, tag);
        }
    }

    fn attach_handlers(&self, document: &mut String) {
        corvid_runtime::page_scripts::attach_events_script(document, self.events.as_deref(), self.quantity.as_deref());
    }
}

pub(super) fn browser_asset(
    bytes: Bytes,
    mime: &'static str,
    versioned: bool,
) -> MethodRouter<Arc<ServeState>> {
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let version = format!("v={digest}");
    let etag = HeaderValue::from_str(&format!("\"{digest}\"")).expect("hex digest is ASCII");
    get(move |RawQuery(query): RawQuery, request: HeaderMap| {
        let immutable = versioned && query.as_deref() == Some(&version);
        let wrong_version = versioned
            && !immutable
            && query.as_deref().is_some_and(|q| {
                q.split('&')
                    .any(|part| part == "v" || part.starts_with("v="))
            });
        let bytes = bytes.clone();
        let etag = etag.clone();
        async move {
            if wrong_version {
                return (StatusCode::NOT_FOUND, [(header::CACHE_CONTROL, "no-store")])
                    .into_response();
            }
            let policy = if immutable {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            let cached = request
                .get_all(header::IF_NONE_MATCH)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .flat_map(|value| value.split(','))
                .map(str::trim)
                .any(|tag| {
                    tag == "*" || tag.trim_start_matches("W/").as_bytes() == etag.as_bytes()
                });
            let mut response = if cached {
                StatusCode::NOT_MODIFIED.into_response()
            } else {
                ([(header::CONTENT_TYPE, mime)], bytes).into_response()
            };
            response.headers_mut().insert(header::ETAG, etag);
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static(policy));
            response
        }
    })
}
