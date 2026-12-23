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
/// as it is. Every page is linked to the app's icon unless it names its
/// own (`crate::page_icon`), whatever its styling.
pub fn with_look(document: &mut String) {
    crate::page_icon::with_icon(document);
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
/// A part of a page (`"<h1>Bonjour</h1>"`) is first finished into a whole
/// page (`crate::page_part`), unless a page script fetched it to put into
/// the page it is on, as `request` says.
///
/// `page_language` is the server's `page language:`, when it declares one:
/// a page whose `<html>` does not say its language is given that one
/// (`crate::page_language`). Both servers finish a page here, so both
/// write it alike.
///
/// A value that cannot be used is an error naming it. The page is then not
/// to be sent: a look is declared, and never quietly put back to the
/// default.
pub fn with_the_look_it_declares(document: &mut String, page_language: Option<&str>, request: crate::page_part::PageRequest<'_>) -> Result<(), String> {
    crate::page_part::as_a_whole_page(document, request);
    if let Some(language) = page_language {
        crate::page_language::with_language(document, language);
    }
    crate::page_icon::with_icon(document);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_names_the_address_the_stylesheet_is_sent_at() {
        assert!(LOOK_LINK.contains(&format!("href=\"{LOOK_PATH}\"")), "{LOOK_LINK}");
        assert!(LOOK_PATH.ends_with(&format!("/{LOOK_NAME}")), "{LOOK_PATH}");
    }
}
