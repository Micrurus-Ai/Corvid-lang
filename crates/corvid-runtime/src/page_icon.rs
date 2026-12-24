//! The icon a browser shows for a Corvid app
//! (docs/proposals/every-app-has-an-icon.md): the Corvid mark, until the
//! app's author sets their own.
//!
//! Every Corvid server sends the mark at the same addresses, and every page
//! it finishes links it, so an app looks the same in a tab whichever server
//! made it.

/// The mark: the drawing corvid-lang.org uses.
pub const ICON_SVG: &str = include_str!("corvid-icon.svg");
/// The mark's file name, under the address browser assets are served at.
pub const ICON_NAME: &str = "corvid-icon.svg";
/// The address every page links the mark at.
pub const ICON_PATH: &str = "/target/wasm/corvid-icon.svg";
/// The address a browser asks for an icon at without reading a page.
pub const FAVICON_PATH: &str = "/favicon.ico";
/// The mark's media type.
pub const ICON_TYPE: &str = "image/svg+xml";
/// The element that links a page to the mark.
pub const ICON_LINK: &str = r#"<link rel="icon" type="image/svg+xml" data-corvid-icon href="/target/wasm/corvid-icon.svg">"#;

/// Whether a page names an icon of its own: its author has chosen one. It
/// links one when a `link` names `icon` among its `rel` words, in any
/// case (`rel="shortcut icon"` too); one written in a script's text or a
/// comment is not a link (`crate::page_tags`).
pub fn has_its_own_icon(document: &str) -> bool {
    crate::page_tags::links_a(document, "icon")
}

/// Link the mark from a page that names no icon of its own. A page with
/// its own icon, or with no `head` to put a link in, is left as it is. The
/// head ends at its `</head>`, in any case, as a browser reads the page.
pub fn with_icon(document: &mut String) {
    if has_its_own_icon(document) {
        return;
    }
    if let Some(end) = crate::page_tags::end_tag_start(document, "head") {
        document.insert_str(end, ICON_LINK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_without_an_icon_is_given_the_mark_once() {
        let mut page = "<html><head><title>Shop</title></head><body></body></html>".to_string();
        with_icon(&mut page);
        assert_eq!(page, format!("<html><head><title>Shop</title>{ICON_LINK}</head><body></body></html>"));
        with_icon(&mut page);
        assert_eq!(page.matches("rel=\"icon\"").count(), 1, "the mark is not linked twice: {page}");
    }

    #[test]
    fn a_page_with_its_own_icon_keeps_it() {
        for own in [
            r#"<link rel="icon" href="/static/shop.png">"#,
            r#"<link REL="Icon" href="/static/shop.png">"#,
            r#"<link rel="shortcut icon" href="/favicon.png">"#,
        ] {
            let written = format!("<html><head>{own}</head><body></body></html>");
            let mut page = written.clone();
            with_icon(&mut page);
            assert_eq!(page, written);
        }
        let mut headless = "<p>no head</p>".to_string();
        with_icon(&mut headless);
        assert_eq!(headless, "<p>no head</p>");
    }

    #[test]
    fn the_link_names_the_address_the_mark_is_sent_at() {
        assert!(ICON_LINK.contains(&format!("href=\"{ICON_PATH}\"")) && ICON_LINK.contains(&format!("type=\"{ICON_TYPE}\"")), "{ICON_LINK}");
        assert!(ICON_PATH.ends_with(&format!("/{ICON_NAME}")), "{ICON_PATH}");
        assert!(ICON_SVG.starts_with("<svg") && ICON_SVG.trim_end().ends_with("</svg>"));
    }
}
