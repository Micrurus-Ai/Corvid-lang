//! Corvid's own look for a page (docs/proposals/pages-look-good-by-default.md):
//! one stylesheet, and the link a built-in page carries to it.
//!
//! Every Corvid server sends the same stylesheet at the same address, so a
//! page looks the same whichever server made it.

/// The stylesheet's file name, under the address browser assets are
/// served at.
pub const LOOK_NAME: &str = "page-look.css";
/// The stylesheet.
pub const LOOK_CSS: &str = include_str!("page-look.css");
/// The address every Corvid server sends the stylesheet at.
pub const LOOK_PATH: &str = "/target/wasm/page-look.css";
/// The element that links a page to the stylesheet.
pub const LOOK_LINK: &str = r#"<link rel="stylesheet" data-corvid-look href="/target/wasm/page-look.css">"#;

/// Whether a page brings styling of its own: a `style` element anywhere,
/// or a stylesheet it links. Its author has taken the look over.
pub fn has_its_own_look(document: &str) -> bool {
    document.contains("<style") || document.contains("rel=\"stylesheet\"") || document.contains("rel=stylesheet")
}

/// Add Corvid's look to a page that brings none of its own. A page with
/// its own styling, or with no `head` to put a link in, is left exactly
/// as it is.
pub fn with_look(document: &mut String) {
    if has_its_own_look(document) {
        return;
    }
    if let Some(end) = document.find("</head>") {
        document.insert_str(end, LOOK_LINK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_names_the_address_the_stylesheet_is_sent_at() {
        assert!(LOOK_LINK.contains(&format!("href=\"{LOOK_PATH}\"")), "{LOOK_LINK}");
        assert!(LOOK_PATH.ends_with(&format!("/{LOOK_NAME}")), "{LOOK_PATH}");
    }
}
