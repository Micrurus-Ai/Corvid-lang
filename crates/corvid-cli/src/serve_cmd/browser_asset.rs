use axum::body::Bytes;
use axum::extract::RawQuery;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::routing::MethodRouter;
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
    /// Whether the program has an action a page's form can be sent to.
    pub(super) has_actions: bool,
}

impl PageScripts {
    pub(super) fn tag(name: &str, bytes: &[u8]) -> String {
        corvid_runtime::page_forms::script_tag(name, bytes)
    }

    /// The scripts of the page a route answers.
    pub(super) fn attach(&self, document: &mut String, fetched_by_a_script: bool) {
        self.attach_handlers(document);
        if let Some(tag) = &self.action_forms {
            corvid_runtime::page_forms::attach_to_a_routes_page(document, tag, self.has_actions, fetched_by_a_script);
        }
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
    // How each request is answered is `corvid_runtime::asset_cache`'s rule,
    // which a built server follows too.
    let digest = corvid_runtime::asset_tag::digest(&bytes);
    get(move |RawQuery(query): RawQuery, request: HeaderMap| {
        let if_none_match: Vec<&str> = request.get_all(header::IF_NONE_MATCH).iter().filter_map(|value| value.to_str().ok()).collect();
        let answer = corvid_runtime::asset_cache::answer(&digest, versioned, query.as_deref(), &if_none_match);
        let bytes = bytes.clone();
        async move {
            let status = StatusCode::from_u16(answer.status).expect("the rule answers a known status");
            let mut response = if answer.sends_body { (status, [(header::CONTENT_TYPE, mime)], bytes).into_response() } else { status.into_response() };
            if let Some(etag) = answer.etag {
                response.headers_mut().insert(header::ETAG, HeaderValue::from_str(&etag).expect("hex digest is ASCII"));
            }
            response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(answer.cache_control));
            // The same bytes for everyone: it keeps this cache rule and is
            // compressed, whoever asks.
            response.extensions_mut().insert(super::answer_headers::FixedFile);
            response
        }
    })
}
