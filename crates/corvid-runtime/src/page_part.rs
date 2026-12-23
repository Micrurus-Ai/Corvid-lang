//! A part of a page sent as a page
//! (docs/proposals/a-part-of-a-page-is-sent-as-a-page.md): a route that
//! returns `"<h1>Bonjour</h1>"` is sent as a whole page, with a title from
//! its first heading and the part in `main`, so the steps that finish every
//! page can give it the server's language and Corvid's look. A part a page
//! script fetches, to put into the page it is on, is sent as it is.
//!
//! Both servers decide here: `corvid serve` from the request's headers, a
//! built server's runner from the same headers its server hands it
//! ([`FETCH_HEADERS_ENV`]). Both call this from
//! `crate::page_look::with_the_look_it_declares`.

use crate::page_language::start_tag_name_end;

/// The request headers that say a script fetched the page, lower case: a
/// browser's `Sec-Fetch-Dest`, and htmx's `HX-Request`.
pub const FETCH_HEADERS: [&str; 2] = ["sec-fetch-dest", "hx-request"];

/// The variable a built server hands an `html` route's runner the values
/// of [`FETCH_HEADERS`] in, as a JSON object of name to value.
pub const FETCH_HEADERS_ENV: &str = "CORVID_PAGE_FETCH_HEADERS";

/// The `Vary` every `html` route's answer carries: the same address answers
/// a part to a script and a page to a person, and a cache must keep them
/// apart.
pub const VARY: &str = "Sec-Fetch-Dest, HX-Request";

/// The request a page answers, as finishing it needs it.
#[derive(Clone, Copy, Debug)]
pub struct PageRequest<'a> {
    /// `METHOD /path` of the route, whose path names a page with no text.
    pub route: &'a str,
    /// Whether a page script fetched it ([`fetched_by_a_script`]).
    pub fetched_by_a_script: bool,
}

/// The `Sec-Fetch-Dest` values a browser sends when it loads a document a
/// person reads: a page, or one in a frame or an embedded object.
const DOCUMENT_DESTINATIONS: [&str; 5] = ["document", "iframe", "frame", "embed", "object"];

/// Whether the request's headers say it is not for a document a person
/// reads, so a part of a page is sent as it is: a browser names what it is
/// loading in `Sec-Fetch-Dest` (`empty` for every `fetch` and
/// `XMLHttpRequest`, and `image`, `script` and so on), and a script cannot
/// change it; htmx sends `HX-Request: true`. `header` gives a header's
/// value by its lower-case name. A request that says neither, such as an
/// older browser opening the page or `curl`, gets the whole page.
pub fn fetched_by_a_script<'a>(header: impl Fn(&str) -> Option<&'a str>) -> bool {
    header(FETCH_HEADERS[0]).is_some_and(|dest| !DOCUMENT_DESTINATIONS.iter().any(|document| dest.trim().eq_ignore_ascii_case(document)))
        || header(FETCH_HEADERS[1]).is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
}

/// [`fetched_by_a_script`] from the JSON object a built server hands its
/// runner in [`FETCH_HEADERS_ENV`]. Text that is not such an object says
/// nothing.
pub fn fetched_by_a_script_from_json(given: &str) -> bool {
    let headers: std::collections::BTreeMap<String, String> = serde_json::from_str(given).unwrap_or_default();
    fetched_by_a_script(|name| headers.get(name).map(String::as_str))
}

/// Whether a document is part of a page: it has no `<html>`, `<head>` or
/// `<body>` start tag, and does not begin with a doctype. A document begun
/// as a whole page in any of those ways is its author's shape.
pub fn is_part_of_a_page(document: &str) -> bool {
    !begins_with_doctype(after_space_and_comments(document)) &&["html", "head", "body"].iter().all(|name| start_tag_name_end(document, name).is_none())
}

/// Finish a part of a page into a whole page, as `ui.page` writes one: the
/// character set, the viewport and a title, and the part in `main` unless
/// it has its own. The language and the look are added after, by the steps
/// that add them to every page. A part a script fetched is left as it is.
///
/// A whole page that leaves out its `<html>` or its head's tags, as HTML
/// allows (`<!doctype html><title>Shop</title><p>Open</p>`), has them
/// written where a browser reads them as being ([`with_the_tags_it_left_out`]),
/// so the same steps give it the language and the look. A whole page with
/// every tag is left as written.
pub fn as_a_whole_page(document: &mut String, request: PageRequest<'_>) {
    if !is_part_of_a_page(document) {
        with_the_tags_it_left_out(document);
        return;
    }
    if request.fetched_by_a_script {
        return;
    }
    // A part with a `<title>` of its own keeps it: a browser names the
    // page by the first title in the document.
    let title = if start_tag_name_end(document, "title").is_some() {
        String::new()
    } else {
        let named = title_of(document).unwrap_or_else(|| {
            let path = request.route.split_once(' ').map_or(request.route, |(_, path)| path);
            escaped(path)
        });
        format!("<title>{named}</title>")
    };
    let body = if start_tag_name_end(document, "main").is_some() { document.clone() } else { format!("<main>{document}</main>") };
    *document = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">{title}</head><body>{body}</body></html>"
    );
}

/// Write the `<html>`, `<head>` and `</head>` tags a whole page left out,
/// each where a browser's reading of the page puts the element it implies,
/// so the page a browser builds is the same and the steps that write the
/// language on `<html>` and the look before `</head>` find them.
///
/// - `<html>` goes after the doctype and the white space and comments that
///   follow it, unless the page has an `<html>` start tag anywhere: one
///   that comes later already gives the page its attributes, and a second
///   is never written.
/// - When the page has no `</head>`, the head ends at the first thing a
///   head cannot hold: text, or an element that is not `base`, `link`,
///   `meta`, `title`, `style`, `script`, `noscript`, `noframes` or
///   `template`. `</head>` is written there, and `<head>` at the head's
///   start when the page has no `<head>` right after its `<html>`.
fn with_the_tags_it_left_out(document: &mut String) {
    let start = document.len() - after_doctype(document).len();
    let html_end = if start_tag_name_end(&document[start..], "html") == Some("<html".len()) {
        let Some(end) = tag_end(&document[start + 1..]) else { return };
        start + 1 + end
    } else if start_tag_name_end(document, "html").is_none() {
        document.insert_str(start, "<html>");
        start + "<html>".len()
    } else {
        return;
    };
    if end_tag_start(document, "head").is_some() {
        return;
    }
    let head_start = document.len() - after_space_and_comments(&document[html_end..]).len();
    let (contents, write_start) = if start_tag_name_end(&document[head_start..], "head") == Some("<head".len()) {
        let Some(end) = tag_end(&document[head_start + 1..]) else { return };
        (head_start + 1 + end, false)
    } else {
        (head_start, true)
    };
    let head_end = contents + head_length(&document[contents..]);
    document.insert_str(head_end, "</head>");
    if write_start {
        document.insert_str(head_start, "<head>");
    }
}

/// The elements a head holds, as a browser reads a head.
const IN_A_HEAD: [&str; 11] = ["base", "basefont", "bgsound", "link", "meta", "title", "style", "script", "noscript", "noframes", "template"];

/// Those of [`IN_A_HEAD`] whose contents run to their end tag.
const WITH_CONTENTS: [&str; 6] = ["title", "style", "script", "noscript", "noframes", "template"];

/// How much of the text at a head's start the head holds: white space,
/// comments and the elements in [`IN_A_HEAD`], each with its contents. A
/// comment or an element that never ends holds the rest of the page.
fn head_length(rest: &str) -> usize {
    let mut at = 0;
    loop {
        let here = &rest[at..];
        let past_space = here.trim_start_matches(|c: char| c.is_ascii_whitespace());
        at += here.len() - past_space.len();
        if let Some(comment) = past_space.strip_prefix("<!--") {
            let Some(end) = comment.find("-->") else { return rest.len() };
            at += "<!--".len() + end + "-->".len();
            continue;
        }
        let Some(after_open) = past_space.strip_prefix('<') else { return at };
        let name = after_open.chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        if !IN_A_HEAD.contains(&name.as_str()) {
            return at;
        }
        let Some(end) = tag_end(after_open) else { return rest.len() };
        at += 1 + end;
        if WITH_CONTENTS.contains(&name.as_str()) {
            let Some(close) = end_tag_start(&rest[at..], &name) else { return rest.len() };
            at += close;
            let Some(end) = tag_end(&rest[at + 1..]) else { return rest.len() };
            at += 1 + end;
        }
    }
}

/// Where the first `</name>` end tag starts, read in any case; a longer
/// name that begins with it (`</header>` for `head`) is not it. `name` is
/// lower case.
fn end_tag_start(document: &str, name: &str) -> Option<usize> {
    start_tag_name_end(document, &format!("/{name}")).map(|name_end| name_end - name.len() - "</".len())
}

/// The document after its doctype and the white space and comments around
/// it; the document after its leading white space and comments when it
/// has no doctype.
fn after_doctype(document: &str) -> &str {
    let start = after_space_and_comments(document);
    if !begins_with_doctype(start) {
        return start;
    }
    tag_end(&start[1..]).map_or("", |end| after_space_and_comments(&start[1 + end..]))
}

/// The longest title made from a part's text when it has no heading.
const LONGEST_TEXT_TITLE: usize = 70;

/// The title a part names itself by: its first heading's text, or else its
/// own text, cut at a word. `None` when it has no text.
fn title_of(part: &str) -> Option<String> {
    let part = &shown(part);
    if let Some(heading) = first_heading(part) {
        let text = text_of(heading);
        if !text.is_empty() {
            return Some(text);
        }
    }
    let text = text_of(part);
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= LONGEST_TEXT_TITLE {
        return Some(text);
    }
    // Cut at the last space within the limit: an entity (`&amp;`) has no
    // space, so a cut there never splits one.
    let limit = text.char_indices().nth(LONGEST_TEXT_TITLE).map_or(text.len(), |(at, _)| at);
    let cut = text[..limit].rfind(' ').filter(|at| *at > 0).unwrap_or_else(|| text[..limit].rfind('&').unwrap_or(limit));
    Some(format!("{}…", text[..cut].trim_end()))
}

/// The inside of the part's first `h1` to `h6` element.
fn first_heading(part: &str) -> Option<&str> {
    let lower = part.to_ascii_lowercase();
    let (level, name_end) = (1..=6)
        .filter_map(|level| start_tag_name_end(part, &format!("h{level}")).map(|end| (level, end)))
        .min_by_key(|(_, end)| *end)?;
    let inside = name_end + tag_end(&part[name_end..])?;
    let close = lower[inside..].find(&format!("</h{level}")).map_or(part.len(), |at| inside + at);
    Some(&part[inside..close])
}

/// What of some HTML a person is shown: its comments, and the contents of
/// its `script`, `style` and `template` elements, left out, with a space
/// where each was.
fn shown(html: &str) -> String {
    let mut kept = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        kept.push_str(&rest[..at]);
        let from = &rest[at..];
        if let Some(comment) = from.strip_prefix("<!--") {
            kept.push(' ');
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let name: String = from[1..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let Some(end) = ["script", "style", "template"].contains(&name.as_str()).then(|| tag_end(&from[1..])).flatten() else {
            kept.push('<');
            rest = &from[1..];
            continue;
        };
        // Past the element's end tag, or to the end when it has none, as a
        // browser reads it.
        let inside = &from[1 + end..];
        let close = format!("</{name}");
        rest = match inside.to_ascii_lowercase().find(&close) {
            Some(at) => tag_end(&inside[at + 1..]).map_or("", |tag| &inside[at + 1 + tag..]),
            None => "",
        };
        kept.push(' ');
    }
    kept.push_str(rest);
    kept
}

/// The text of some HTML a person is shown ([`shown`]) as a title holds it:
/// tags taken out, white space made single spaces, and entities kept as
/// written. A `<` or `>` that is text is written `&lt;` or `&gt;`, so the
/// title can never end early or open an element.
fn text_of(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        text.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let is_tag = after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?');
        if !is_tag {
            text.push('<');
            rest = after;
            continue;
        }
        let name: String = after.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let Some(end) = tag_end(after) else {
            rest = "";
            break;
        };
        rest = &after[end..];
        if !PHRASING.contains(&name.as_str()) {
            text.push(' ');
        }
    }
    text.push_str(rest);
    text.split_whitespace().collect::<Vec<_>>().join(" ").replace('<', "&lt;").replace('>', "&gt;")
}

/// Elements whose tags sit inside a word, which take no space.
const PHRASING: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "cite", "code", "data", "dfn", "em", "i", "kbd", "mark", "q", "s", "samp", "small", "span", "strong", "sub", "sup", "time", "u", "var",
];

/// Where a tag ends, read from just after its `<`: past the `>` that is not
/// inside a quoted value. `None` when it never ends.
fn tag_end(after_open: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in after_open.char_indices() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at + 1),
            (None, _) => {}
        }
    }
    None
}

/// Whether some text begins with a doctype, read in any case. It is read
/// by letters, so text whose ninth byte falls inside a letter is never
/// split.
fn begins_with_doctype(text: &str) -> bool {
    text.get(..9).is_some_and(|start| start.eq_ignore_ascii_case("<!doctype"))
}

/// The document after a leading byte order mark, white space and comments.
/// A byte order mark is not text: a browser reads the page after it.
fn after_space_and_comments(document: &str) -> &str {
    let mut rest = document.strip_prefix('\u{feff}').unwrap_or(document).trim_start();
    while let Some(comment) = rest.strip_prefix("<!--") {
        rest = comment.find("-->").map_or("", |end| comment[end + 3..].trim_start());
    }
    rest
}

/// Text written into a page as text.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finished(part: &str) -> String {
        let mut page = part.to_string();
        as_a_whole_page(&mut page, PageRequest { route: "GET /notes/{id}", fetched_by_a_script: false });
        page
    }

    fn title(part: &str) -> String {
        let page = finished(part);
        let start = page.find("<title>").expect("a title") + "<title>".len();
        page[start..start + page[start..].find("</title>").expect("its end")].to_string()
    }

    #[test]
    fn a_part_is_finished_as_ui_page_writes_a_page() {
        assert_eq!(
            finished("<h1>Bonjour</h1>"),
            "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Bonjour</title></head><body><main><h1>Bonjour</h1></main></body></html>"
        );
    }

    #[test]
    fn what_counts_as_part_of_a_page() {
        for part in ["<h1>Hi</h1>", "Saved.", "", "<header><h1>Hi</h1></header>", "<html-card></html-card>", "<bodyguard>x</bodyguard>", "<!-- note --><p>x</p>"] {
            assert!(is_part_of_a_page(part), "{part}");
        }
        for whole in [
            "<!doctype html><html><body></body></html>",
            "  <!-- made by hand -->\n<!DOCTYPE html><title>x</title><p>x",
            "<HTML><p>x</p></HTML>",
            "<head><title>x</title></head><p>x</p>",
            "<p>x</p><BODY>",
        ] {
            assert!(!is_part_of_a_page(whole), "{whole}");
        }
        let whole = "<!doctype html><html><head><title>x</title></head><body><p>x</p></body></html>";
        assert_eq!(finished(whole), whole, "a whole page with all its tags is left as written");
    }

    #[test]
    fn a_page_that_leaves_out_its_html_and_head_tags_has_them_written_where_a_browser_reads_them() {
        assert_eq!(finished("<!doctype html><title>Shop</title><p>Open</p>"), "<!doctype html><html><head><title>Shop</title></head><p>Open</p>");
        // The doctype is read in any case, after a byte order mark, white
        // space and comments; a comment after it stays outside `<html>`,
        // where a browser puts it.
        assert_eq!(
            finished("\u{feff} <!-- by hand -->\n<!DOCTYPE html>\n<!-- shop --><meta charset=\"utf-8\">\n<title>a < b</title><p>Open"),
            "\u{feff} <!-- by hand -->\n<!DOCTYPE html>\n<!-- shop --><html><head><meta charset=\"utf-8\">\n<title>a < b</title></head><p>Open"
        );
        // The head ends at the first thing a head cannot hold: text, or an
        // element of the body. A script's or a style's text, even one that
        // reads like a tag, is inside the head, as is white space.
        assert_eq!(
            finished("<!doctype html><script>let x = '<p>';</script><STYLE>p{}</STYLE> Open"),
            "<!doctype html><html><head><script>let x = '<p>';</script><STYLE>p{}</STYLE> </head>Open"
        );
        assert_eq!(finished("<!doctype html><body><p>x</p>"), "<!doctype html><html><head></head><body><p>x</p>");
        assert_eq!(finished("<p>x</p><BODY>"), "<html><head></head><p>x</p><BODY>");
        assert_eq!(finished("<!doctype html><linked>x"), "<!doctype html><html><head></head><linked>x", "`<linked>` is not `<link>`");
        // A page with its `<html>` gets only the head; one with its `<head>`
        // only the head's end; one with its head's end only `<html>`.
        assert_eq!(finished("<!doctype html><HTML class=\"x\"><title>x</title><p>x"), "<!doctype html><HTML class=\"x\"><head><title>x</title></head><p>x");
        assert_eq!(finished("<!doctype html><head><title>x</title><p>x"), "<!doctype html><html><head><title>x</title></head><p>x");
        assert_eq!(finished("<head><title>x</title></head><p>x</p>"), "<html><head><title>x</title></head><p>x</p>");
        assert_eq!(finished("<HTML><p>x</p></HTML>"), "<HTML><head></head><p>x</p></HTML>");
        // A page whose `<html>` comes later is not given a second one, and
        // `</header>` is not the head's end.
        assert_eq!(finished("<!doctype html><p>x</p><html lang=\"de\">"), "<!doctype html><p>x</p><html lang=\"de\">");
        assert_eq!(finished("<!doctype html><title>x</title><header>y</header>"), "<!doctype html><html><head><title>x</title></head><header>y</header>");
        // A head that never ends (a title with no end tag) ends with the page.
        assert_eq!(finished("<!doctype html><title>x"), "<!doctype html><html><head><title>x</head>");
    }

    #[test]
    fn a_page_that_leaves_out_its_html_says_the_declared_language_and_gets_the_look() {
        let finish = |page: &str, fetched_by_a_script: bool| {
            let mut page = page.to_string();
            crate::page_look::with_the_look_it_declares(&mut page, Some("fr"), PageRequest { route: "GET /", fetched_by_a_script }).expect("finished");
            page
        };
        let page = finish("<!doctype html><title>Shop</title><p>Open</p>", false);
        assert_eq!(
            page,
            format!("<!doctype html><html lang=\"fr\"><head><title>Shop</title>{}{}</head><p>Open</p>", crate::page_icon::ICON_LINK, crate::page_look::LOOK_LINK)
        );
        // A whole page a script fetched is finished all the same, as one
        // with every tag already is.
        assert_eq!(finish("<!doctype html><title>Shop</title><p>Open</p>", true), page);
        // One that says its own language keeps it.
        let own = finish("<!doctype html><html lang=\"de\"><title>Laden</title><p>Offen</p>", false);
        assert!(own.starts_with("<!doctype html><html lang=\"de\"><head><title>Laden</title>"), "{own}");
    }

    #[test]
    fn a_page_that_begins_with_a_byte_order_mark_or_a_wide_letter_is_read_safely() {
        // A byte order mark before the doctype is not text: the page is
        // whole. Text whose ninth byte falls inside a letter is read
        // without splitting it.
        assert!(!is_part_of_a_page("\u{feff}<!doctype html><title>x</title><p>x"));
        assert!(is_part_of_a_page("ééééé"));
        assert!(finished("ééééé").contains("<main>ééééé</main>"));
    }

    #[test]
    fn the_title_is_the_first_headings_text() {
        assert_eq!(title("<p>Intro</p><h2>Later <em>one</em></h2><h1>Last</h1>"), "Later one");
        assert_eq!(title("<H3 data-x=\"a>b\">Tom &amp; <b>J</b>erry</H3>"), "Tom &amp; Jerry");
        assert_eq!(title("<h1>a < b > c</h1>"), "a &lt; b &gt; c");
        assert_eq!(title("<h1>\n  Two\n  lines </h1>"), "Two lines");
        assert_eq!(title("<h1><img alt=\"x\"></h1><p>Words</p>"), "Words", "an empty heading names nothing");
    }

    #[test]
    fn with_no_heading_the_parts_text_is_the_title_cut_at_a_word() {
        assert_eq!(title("<p>Write a name.</p><p>Then send it.</p>"), "Write a name. Then send it.");
        assert_eq!(title("<script>let x = '<h1>no</h1>';</script><style>p{}</style><p>Shown</p>"), "Shown");
        assert_eq!(title("<!-- <h1>hidden</h1> --><p>Seen</p>"), "Seen");
        let long = "word ".repeat(30);
        let cut = title(&format!("<p>{long}</p>"));
        assert!(cut.ends_with("word…") && cut.chars().count() <= LONGEST_TEXT_TITLE + 1, "{cut}");
        let entities = "&amp;".repeat(20);
        let cut = title(&format!("<p>{entities}</p>"));
        assert!(cut.ends_with("&amp;…"), "an entity is never split: {cut}");
    }

    #[test]
    fn a_part_with_no_text_is_named_by_its_path_and_one_with_its_own_title_keeps_it() {
        assert_eq!(title("<img src=\"/x.png\" alt=\"\">"), "/notes/{id}");
        let own = finished("<title>Mine</title><p>x</p>");
        assert_eq!(own.matches("<title>").count(), 1, "{own}");
        assert!(own.contains("<body><main><title>Mine</title><p>x</p></main>"), "{own}");
    }

    #[test]
    fn a_part_with_its_own_main_is_not_put_in_another() {
        assert!(finished("<main><h1>x</h1></main>").contains("<body><main><h1>x</h1></main></body>"));
    }

    #[test]
    fn a_part_a_script_fetched_is_left_as_it_is() {
        let mut part = "<h1>Bonjour</h1>".to_string();
        as_a_whole_page(&mut part, PageRequest { route: "GET /", fetched_by_a_script: true });
        assert_eq!(part, "<h1>Bonjour</h1>");
    }

    #[test]
    fn which_requests_a_script_made() {
        let asked = |pairs: &'static [(&'static str, &'static str)]| fetched_by_a_script(|name| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| *v));
        assert!(asked(&[("sec-fetch-dest", "empty")]));
        assert!(asked(&[("sec-fetch-dest", " Empty ")]));
        assert!(asked(&[("hx-request", "true")]));
        assert!(!asked(&[]));
        assert!(!asked(&[("sec-fetch-dest", "document")]));
        assert!(!asked(&[("sec-fetch-dest", "iframe")]));
        assert!(!asked(&[("sec-fetch-dest", "Frame")]));
        assert!(!asked(&[("sec-fetch-dest", "object")]));
        assert!(asked(&[("sec-fetch-dest", "image")]), "a browser loading an image is not loading a page");
        assert!(asked(&[("sec-fetch-dest", "script")]));
        assert!(!asked(&[("hx-request", "false")]));
        assert!(fetched_by_a_script_from_json(r#"{"sec-fetch-dest":"empty"}"#));
        assert!(!fetched_by_a_script_from_json(r#"{"sec-fetch-dest":"document"}"#));
        assert!(!fetched_by_a_script_from_json("not json"));
    }
}
