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

/// How every page Corvid writes begins its head: the character set, and
/// the viewport, so a phone draws the page at its own width and not as a
/// desk's page made small. A page Corvid writes itself ([`built_in_page`])
/// and a part of a page sent as a page (`crate::page_part`) both begin with
/// it; `ui.page` in `std/ui.cor` writes the same two elements, held equal
/// by `ui_page_begins_its_head_as_a_built_in_page_does`.
pub const HEAD_START: &str = "<meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">";

/// The page's live region
/// (docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md):
/// empty until the page has something to say, such as that a form was sent
/// (`page_forms/sent-notice.js`). It is on the page from the start, because
/// a screen reader says words that arrive in a region it already knows. It
/// can be given focus, for when what was said is the only place left to be.
///
/// It is a polite live region by `aria-live`, and not by `role="status"`:
/// an application's own status messages have that role (`ui.form_region`,
/// a keyed list), and a page or a test that asks for "the status" must
/// still find the one it wrote.
pub const NOTICE_REGION: &str = "<p aria-live=\"polite\" aria-atomic=\"true\" data-corvid-notice tabindex=\"-1\"></p>";

/// Put the live region first in the page's `main`, once. A page with no
/// `main` is left as it is; the page script makes the region there when it
/// first has something to say.
fn with_notice_region(document: &mut String) {
    // Read as a browser reads the page's tags: a region written in a
    // framed page's text (`srcdoc`) is that page's, not this one's.
    let mut main = None;
    for tag in crate::page_tags::tags(document).filter(|tag| !tag.is_end) {
        if tag.attribute(document, "data-corvid-notice").is_some() {
            return;
        }
        if tag.name == "main" && main.is_none() {
            main = Some(tag.end);
        }
    }
    if let Some(after_main) = main {
        document.insert_str(after_main, NOTICE_REGION);
    }
}

/// A page Corvid writes itself, in its own words: the sign-in pages, the
/// approver's pages, a refused form, a failure. `title` is text and is
/// escaped here; `main` is markup, already escaped by its writer.
///
/// The one place such a page's head is written, so none can leave out the
/// viewport or the language. The words of these pages are English, and the
/// page says so.
pub fn built_in_page(title: &str, main: &str) -> String {
    built_in_page_with(title, "<main>", main)
}

/// [`built_in_page`] whose `main` element is opened as `main_open` (`<main
/// data-…>`), for a page a script tells apart by a mark on it.
pub fn built_in_page_with(title: &str, main_open: &str, main: &str) -> String {
    let title = title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut page = format!("<!doctype html><html lang=\"en\"><head>{HEAD_START}<title>{title}</title></head><body>{main_open}{main}</main></body></html>");
    with_look(&mut page);
    page
}

/// Whether a page brings styling of its own: a `style` element anywhere,
/// or a stylesheet it links. Its author has taken the look over. Both are
/// read as a browser reads the page's tags (`crate::page_tags`): in any
/// case, and never in a script's text or a comment.
pub fn has_its_own_look(document: &str) -> bool {
    crate::page_tags::start_tag_name_end(document, "style").is_some() || crate::page_tags::links_a(document, "stylesheet")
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
    if let Some(end) = crate::page_tags::end_tag_start(document, "head") {
        document.insert_str(end, LOOK_LINK);
        with_notice_region(document);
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
/// Every page, whatever its styling, has the buttons in its tables' rows
/// named for their rows (`crate::row_buttons`). A page that takes Corvid's
/// look is given the page's live region ([`NOTICE_REGION`]).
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
    // A button in a table's row says its row in its name. A part a script
    // fetched is left: its rows would be numbered as the page's own are.
    if !crate::page_part::is_part_of_a_page(document) {
        crate::row_buttons::named_for_their_rows(document);
    }
    if has_its_own_look(document) {
        return Ok(());
    }
    let values = declared_look_values(document)?;
    if let Some(end) = crate::page_tags::end_tag_start(document, "head") {
        document.insert_str(end, &format!("{LOOK_LINK}{values}"));
        with_notice_region(document);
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

    /// A phone draws a page with no viewport as a desk's page made small.
    /// Seven pages were each written by a `format!` of their own and had
    /// none; every one is now written here.
    #[test]
    fn a_built_in_page_says_its_language_its_viewport_and_its_title() {
        let page = built_in_page("Fish & <chips>", "<h1>Fish &amp; chips</h1>");
        assert!(page.starts_with(&format!("<!doctype html><html lang=\"en\"><head>{HEAD_START}<title>Fish &amp; &lt;chips&gt;</title>")), "{page}");
        assert!(page.contains("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"), "{page}");
        assert!(page.contains(LOOK_LINK), "{page}");
        assert!(page.ends_with("<h1>Fish &amp; chips</h1></main></body></html>"), "{page}");
        let marked = built_in_page_with("Done", "<main data-mark>", "<p>x</p>");
        assert!(marked.contains("<body><main data-mark>"), "{marked}");
    }

    /// No page had a live region (readiness item 707). A page that takes
    /// Corvid's look has one, first in its `main`, empty, written once.
    #[test]
    fn a_page_that_takes_the_look_has_an_empty_live_region_first_in_its_main() {
        let built = built_in_page("Approvals", "<h1>Approvals</h1>");
        assert!(built.contains(&format!("<body><main>{NOTICE_REGION}<h1>Approvals</h1></main>")), "{built}");
        let page = finished("<!doctype html><html><head><title>Shop</title></head><body><header>Shop</header><MAIN class=\"x\"><h1>Shop</h1></MAIN></body></html>");
        assert!(page.contains(&format!("<MAIN class=\"x\">{NOTICE_REGION}<h1>Shop</h1></MAIN>")), "{page}");
        assert_eq!(page.matches("data-corvid-notice").count(), 1);
        // Finished again, it has the one region still.
        assert_eq!(finished(&page).matches("data-corvid-notice").count(), 1);
        // A page with its own styling is not given an element it did not
        // write, and a page with no `main` has nowhere to put one: the
        // page script makes the region there when it has something to say.
        for own in [
            "<!doctype html><html><head><style>p{}</style></head><body><main><h1>Shop</h1></main></body></html>",
            "<!doctype html><html><head><title>Shop</title></head><body><h1>Shop</h1></body></html>",
        ] {
            assert!(!finished(own).contains("data-corvid-notice"), "{own}");
        }
    }

    /// A button in a table's row says its row (readiness item 707), on a
    /// page with Corvid's look or its own; a part of a page a script
    /// fetched is left as it is.
    #[test]
    fn a_finished_page_names_the_buttons_in_its_tables_rows() {
        let table = "<table><tr><td>Lamp</td><td><form data-corvid-action=\"give_away\"><button type=\"submit\">Give away</button></form></td></tr></table>";
        let named = "<button id=\"corvid-row-1-button-1\" aria-labelledby=\"corvid-row-1-button-1 corvid-row-1\" type=\"submit\">Give away</button>";
        assert!(finished(&format!("<!doctype html><html><head><title>x</title></head><body><main>{table}</main></body></html>")).contains(named));
        assert!(finished(&format!("<!doctype html><html><head><style>p{{}}</style></head><body>{table}</body></html>")).contains(named));
        // A part a person's browser loads is sent as a whole page, named.
        assert!(finished(table).contains(named));
        let mut fetched = table.to_string();
        with_the_look_it_declares(&mut fetched, None, crate::page_part::PageRequest { route: "GET /rows", fetched_by_a_script: true }).expect("finished");
        assert_eq!(fetched, table);
    }

    /// `ui.page` is Corvid source and cannot call [`built_in_page`], so it
    /// writes the head's first two elements itself. This holds the copies
    /// equal: a page from `ui.page` and a page Corvid writes begin alike.
    #[test]
    fn ui_page_begins_its_head_as_a_built_in_page_does() {
        let ui = include_str!("../../../std/ui.cor");
        let as_corvid_writes_it = format!("<head>{}<title>", HEAD_START.replace('"', "\\\""));
        assert!(ui.contains(&as_corvid_writes_it), "std/ui.cor's `document_page` no longer begins its head with {HEAD_START}");
    }

    fn finished(page: &str) -> String {
        let mut page = page.to_string();
        with_the_look_it_declares(&mut page, Some("fr"), crate::page_part::PageRequest { route: "GET /", fetched_by_a_script: false }).expect("finished");
        page
    }

    #[test]
    fn a_tag_written_inside_a_script_a_style_or_a_comment_is_never_read_as_the_pages_own() {
        use crate::page_icon::ICON_LINK;
        // The `<html>` and `</head>` inside the script's string are its
        // text: the language goes on the `<html>` a browser reads, and the
        // script reaches the browser exactly as written.
        let script = r#"<script>let s = "<html><style></head>"; let t = '<link rel=stylesheet>';</script>"#;
        assert_eq!(
            finished(&format!("<!doctype html>{script}<title>Shop</title><p>Open</p>")),
            format!("<!doctype html><html lang=\"fr\"><head>{script}<title>Shop</title>{ICON_LINK}{LOOK_LINK}</head><p>Open</p>")
        );
        // A comment that holds tags, and a title or a style that reads like
        // one, hold none.
        assert_eq!(
            finished("<!doctype html><html><head><!-- <html lang=\"de\"></head> --><title>a <style> b</title></head><body></body></html>"),
            format!("<!doctype html><html lang=\"fr\"><head><!-- <html lang=\"de\"></head> --><title>a <style> b</title>{ICON_LINK}{LOOK_LINK}</head><body></body></html>")
        );
        assert_eq!(
            finished("<!doctype html><html><head><style>p::after{content:\"</head>\"}</style></head><body></body></html>"),
            format!("<!doctype html><html lang=\"fr\"><head><style>p::after{{content:\"</head>\"}}</style>{ICON_LINK}</head><body></body></html>")
        );
    }

    #[test]
    fn a_tag_inside_a_scripts_escaped_text_is_never_read_as_the_pages_own() {
        use crate::page_icon::ICON_LINK;
        // After `<!--<script>` in a script's text, a browser reads the next
        // `</script>` as text, so the `<html>`, `<style>` and `</head>` after
        // it are still the script's. The script reaches the browser exactly
        // as written.
        let script = r#"<script>let s = "<!--<script>"; let t = "</script><html><style></head>";</script>"#;
        assert_eq!(
            finished(&format!("<!doctype html>{script}<title>Shop</title><p>Open</p>")),
            format!("<!doctype html><html lang=\"fr\"><head>{script}<title>Shop</title>{ICON_LINK}{LOOK_LINK}</head><p>Open</p>")
        );
    }

    #[test]
    fn the_pages_own_tags_are_read_in_any_case() {
        use crate::page_icon::ICON_LINK;
        // `</HEAD>` is the head's end: the page gets the icon and the look.
        assert_eq!(
            finished("<!DOCTYPE HTML><HTML><HEAD><TITLE>Shop</TITLE></HEAD><BODY></BODY></HTML>"),
            format!("<!DOCTYPE HTML><HTML lang=\"fr\"><HEAD><TITLE>Shop</TITLE>{ICON_LINK}{LOOK_LINK}</HEAD><BODY></BODY></HTML>")
        );
        // `<STYLE>` is the page's own look: Corvid's is not put on top.
        assert_eq!(
            finished("<!doctype html><html><head><STYLE>p{}</STYLE></head><body></body></html>"),
            format!("<!doctype html><html lang=\"fr\"><head><STYLE>p{{}}</STYLE>{ICON_LINK}</head><body></body></html>")
        );
        // `</SCRIPT>` ends a script.
        assert_eq!(
            finished("<!doctype html><html><head><SCRIPT>1</SCRIPT></head><body></body></html>"),
            format!("<!doctype html><html lang=\"fr\"><head><SCRIPT>1</SCRIPT>{ICON_LINK}{LOOK_LINK}</head><body></body></html>")
        );
        // A stylesheet linked as `REL="Stylesheet"` is the page's own look too.
        assert_eq!(
            finished("<!doctype html><html><head><LINK REL=\"Stylesheet\" href=\"/a.css\"></head><body></body></html>"),
            format!("<!doctype html><html lang=\"fr\"><head><LINK REL=\"Stylesheet\" href=\"/a.css\">{ICON_LINK}</head><body></body></html>")
        );
    }
}
