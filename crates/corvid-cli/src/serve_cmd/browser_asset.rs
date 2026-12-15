use axum::body::Bytes;
use axum::extract::RawQuery;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::routing::MethodRouter;
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::sync::Arc;

use super::ServeState;

/// Corvid's own look for a page (docs/proposals/pages-look-good-by-default.md):
/// one stylesheet, served beside the scripts.
pub(super) const LOOK_NAME: &str = "page-look.css";
pub(super) const LOOK_CSS: &str = include_str!("page-look.css");
const LOOK_LINK: &str = r#"<link rel="stylesheet" data-corvid-look href="/target/wasm/page-look.css">"#;

/// Whether a page brings styling of its own: a `style` element anywhere,
/// or a stylesheet it links. Its author has taken the look over.
fn has_its_own_look(document: &str) -> bool {
    document.contains("<style") || document.contains("rel=\"stylesheet\"") || document.contains("rel=stylesheet")
}

/// Add Corvid's look to a page that brings none of its own. A page with
/// its own styling, or with no `head` to put a link in, is left exactly
/// as it is.
pub(crate) fn with_look(document: &mut String) {
    if has_its_own_look(document) {
        return;
    }
    if let Some(end) = document.find("</head>") {
        document.insert_str(end, LOOK_LINK);
    }
}

/// [`with_look`] for a page the application wrote, which may keep the look
/// and change a few of its values with `ui.accent`, `ui.corners` and
/// `ui.typeface` (docs/proposals/keep-the-look-change-a-colour.md). The
/// values follow the stylesheet, so they are the ones it draws with.
///
/// A value that cannot be used is an error naming it. The page is then not
/// to be sent: a look is declared, and never quietly put back to the
/// default.
pub(super) fn with_the_look_it_declares(document: &mut String) -> Result<(), String> {
    if has_its_own_look(document) {
        return Ok(());
    }
    let values = declared_look_values(document)?;
    if let Some(end) = document.find("</head>") {
        document.insert_str(end, &format!("{LOOK_LINK}{values}"));
    }
    Ok(())
}

/// The mark `std:ui` writes for one value of the look.
const LOOK_VALUE_MARK: &str = "<span hidden data-corvid-look=\"";

/// The `style` element that sets the values a page declares, or nothing
/// when it declares none.
fn declared_look_values(document: &str) -> Result<String, String> {
    let mut rules = String::new();
    for mark in document.split(LOOK_VALUE_MARK).skip(1) {
        let unreadable = || "this page's look has a value Corvid cannot read; use `ui.accent`, `ui.corners` or `ui.typeface`".to_string();
        let (name, rest) = mark.split_once("\" data-value=\"").ok_or_else(unreadable)?;
        let (value, _) = rest.split_once('"').ok_or_else(unreadable)?;
        match name {
            "accent" => {
                let [red, green, blue] = hex_colour(value)
                    .ok_or_else(|| format!("`ui.accent(\"{value}\")`: an accent is a hex colour such as `#7c3aed` or `#73e`"))?;
                // Text on the colour is whichever of white and near-black
                // stands further from it (WCAG relative luminance).
                let light = |channel: u8| {
                    let part = f64::from(channel) / 255.0;
                    if part <= 0.03928 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
                };
                let luminance = 0.2126 * light(red) + 0.7152 * light(green) + 0.0722 * light(blue);
                let on_it = if luminance > 0.179 { "#111113" } else { "#ffffff" };
                let colour = format!("#{}", corvid_hex::encode(&[red, green, blue]));
                rules.push_str(&format!("--accent:{colour};--solid:{colour};--on-solid:{on_it};--ring:rgba({red},{green},{blue},.32);"));
            }
            "corners" => {
                let pixels = value.parse::<u32>().ok().filter(|pixels| *pixels <= 32)
                    .ok_or_else(|| format!("`ui.corners({value})`: corners are a whole number of pixels from 0 to 32"))?;
                rules.push_str(&format!("--radius:{pixels}px;"));
            }
            "typeface" => {
                let named = !value.trim().is_empty()
                    && value.len() <= 60
                    && value.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == ' ' || letter == '-');
                if !named {
                    return Err(format!("`ui.typeface(\"{value}\")`: a typeface is its name, such as `Georgia` or `IBM Plex Sans`, in letters, digits, spaces and hyphens"));
                }
                rules.push_str(&format!("--sans:\"{}\",var(--sans-own);", value.trim()));
            }
            other => return Err(format!("this page's look names `{other}`, which is not a value of the look")),
        }
    }
    Ok(if rules.is_empty() { String::new() } else { format!("<style data-corvid-look-values>:root{{{rules}}}</style>") })
}

/// `#7c3aed` or `#73e` as red, green and blue.
fn hex_colour(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = match digits.len() {
        3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        6 => digits.to_string(),
        _ => return None,
    };
    // The one hex reader the workspace has; it takes either case.
    <[u8; 3]>::try_from(corvid_hex::decode(&full).ok()?).ok()
}

#[derive(Default)]
pub(super) struct PageScripts {
    pub(super) events: Option<String>,
    pub(super) action_forms: Option<String>,
    pub(super) quantity: Option<String>,
}

impl PageScripts {
    pub(super) fn tag(name: &str, bytes: &[u8]) -> String {
        let digest = STANDARD.encode(Sha256::digest(bytes));
        format!(
            r#"<script type="module" data-corvid-ui integrity="sha256-{digest}" src="/target/wasm/{name}"></script>"#
        )
    }

    pub(super) fn attach(&self, document: &mut String) {
        self.attach_handlers(document);
        // The script fills a form's CSRF field: a form to an action, and a
        // form to a route that changes something.
        if !document.contains("data-corvid-action")
            && !document.contains("data-corvid-form-region")
            && !document.contains(corvid_types::action_input::ROUTE_FORM_MARK)
        {
            return;
        }
        if let (Some(tag), Some(end)) = (&self.action_forms, document.rfind("</body>")) {
            document.insert_str(end, tag);
        }
    }

    fn attach_handlers(&self, document: &mut String) {
        const ENTRY: &str =
            r#"<script type="module" data-corvid-ui src="/target/wasm/events.js"></script>"#;
        let Some(main) = document.strip_suffix("</main></body></html>") else {
            return;
        };
        let Some(content) = main.strip_suffix(ENTRY) else {
            return;
        };
        let tag = self
            .quantity
            .as_ref()
            .filter(|_| is_quantity_page(content))
            .or(self.events.as_ref());
        if let Some(tag) = tag {
            document.replace_range(content.len()..main.len(), tag);
        }
    }
}

/// Recognize the standard document footer and only the controls this smaller entrypoint binds.
fn is_quantity_page(content: &str) -> bool {
    if !content.contains("<div data-corvid-quantity-field>") {
        return false;
    }
    let normalized = content.to_ascii_lowercase();
    if normalized.contains("<script") || normalized.contains("<corvid-") {
        return false;
    }
    normalized.split("data-").skip(1).all(|suffix| {
        let name = suffix
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .next();
        matches!(
            name,
            Some("corvid-quantity-field" | "corvid-quantity" | "corvid-list" | "corvid-key" | "corvid-move")
        )
    })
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
