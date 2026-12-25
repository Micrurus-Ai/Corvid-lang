//! A page's tags, read as a browser reads them, for every step that
//! finishes a page: a part of a page made whole (`crate::page_part`), the
//! language on `<html>` (`crate::page_language`), the icon and the look
//! before `</head>` (`crate::page_icon`, `crate::page_look`) and the forms
//! script before `</body>` (`crate::page_forms`). Both servers finish a page
//! through those steps, so both read its tags here.
//!
//! What a browser does not read as a tag is never one here:
//!
//! - the text of an element whose contents are only text up to its own end
//!   tag ([`HOLDS_ONLY_TEXT`]): `script`, `style`, `textarea`, `title` and
//!   the rest, so `<script>let s = "<html>"</script>` has no `<html>`;
//! - a comment (`<!-- <html> -->`), a doctype, and a `<?…>` or `<!…>` that
//!   a browser reads as a comment;
//! - a `<` that does not begin a tag (`a < b`).
//!
//! A tag's name is read in any case: `</HEAD>` ends the head and `<STYLE>`
//! is a style.

/// The elements whose contents a browser reads as text up to their own end
/// tag, in any case: the raw text elements (`script`, `style`), the
/// escapable raw text elements (`textarea`, `title`), and those a browser's
/// reading of a page treats the same (`xmp`, `iframe`, `noembed`,
/// `noframes`). `plaintext` holds the rest of the page.
pub(crate) const HOLDS_ONLY_TEXT: [&str; 9] = ["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "plaintext"];

/// One tag of a page, by its place in the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tag {
    /// Where its `<` is.
    pub start: usize,
    /// Where its name ends: attributes follow here.
    pub name_end: usize,
    /// Just past its `>`.
    pub end: usize,
    /// Its name, lower case.
    pub name: String,
    /// Whether it is an end tag (`</head>`).
    pub is_end: bool,
}

impl Tag {
    /// The value of the tag's attribute `name`, read in any case: `""` for
    /// one written with no value, `None` when it has none.
    pub fn attribute<'a>(&self, document: &'a str, name: &str) -> Option<&'a str> {
        attribute(&document[self.name_end..self.end], name)
    }
}

/// Every tag of a page, in order ([the module's rules](self)).
pub(crate) fn tags(document: &str) -> Tags<'_> {
    Tags { document, at: 0 }
}

/// The tags of a page, read one by one ([`tags`]).
pub(crate) struct Tags<'a> {
    document: &'a str,
    at: usize,
}

impl Iterator for Tags<'_> {
    type Item = Tag;

    fn next(&mut self) -> Option<Tag> {
        let document = self.document;
        loop {
            let start = self.at + document.get(self.at..)?.find('<')?;
            let after = &document[start + 1..];
            if let Some(comment) = after.strip_prefix("!--") {
                // `<!-->` and `<!--->` are empty comments; any other runs
                // to `-->`, or to the end of the page.
                let length = if comment.starts_with('>') {
                    1
                } else if comment.starts_with("->") {
                    2
                } else {
                    comment.find("-->").map_or(comment.len(), |end| end + 3)
                };
                self.at = start + 1 + 3 + length;
                continue;
            }
            let is_end = after.starts_with('/');
            let name_start = start + 1 + usize::from(is_end);
            let begins_a_name = document[name_start..].starts_with(|c: char| c.is_ascii_alphabetic());
            if !begins_a_name {
                if is_end || after.starts_with(['!', '?']) {
                    // `</>` is nothing; `<!doctype …>`, `<?…>` and `</1>`
                    // are read as comments, to the first `>`.
                    self.at = after.find('>').map_or(document.len(), |end| start + 1 + end + 1);
                } else {
                    self.at = start + 1;
                }
                continue;
            }
            let name_length = document[name_start..].find(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c' | '/' | '>')).unwrap_or(document.len() - name_start);
            let name_end = name_start + name_length;
            // A tag that never ends is not one: a browser drops it.
            let end = start + 1 + tag_end(after)?;
            let name = document[name_start..name_end].to_ascii_lowercase();
            self.at = end;
            if !is_end && HOLDS_ONLY_TEXT.contains(&name.as_str()) {
                let contents = &document[end..];
                let text_length = match name.as_str() {
                    "plaintext" => None,
                    "script" => script_end(contents),
                    _ => text_end(contents, &name),
                };
                self.at = end + text_length.unwrap_or(contents.len());
            }
            return Some(Tag { start, name_end, end, name, is_end });
        }
    }
}

/// Where the end tag of an element that holds only text starts, read from
/// just after its start tag: `</name` in any case, followed by white space,
/// `/` or `>`. `None` when it never ends. A script's text has escapes of
/// its own and is read by [`script_end`].
fn text_end(contents: &str, name: &str) -> Option<usize> {
    let bytes = contents.as_bytes();
    let mut from = 0;
    while let Some(found) = contents[from..].find("</") {
        let at = from + found;
        let name_end = at + 2 + name.len();
        let named = bytes.get(at + 2..name_end).is_some_and(|written| written.eq_ignore_ascii_case(name.as_bytes()));
        if named && ends_a_name(bytes.get(name_end)) {
            return Some(at);
        }
        from = at + 2;
    }
    None
}

/// Whether a byte ends a tag's name: white space, `/` or `>`.
fn ends_a_name(byte: Option<&u8>) -> bool {
    matches!(byte, Some(b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>'))
}

/// The ASCII letters at the start of `bytes`, and whether they spell
/// `script` in any case and are followed by white space, `/` or `>`.
fn letters_spell_script(bytes: &[u8]) -> (usize, bool) {
    let letters = bytes.iter().take_while(|byte| byte.is_ascii_alphabetic()).count();
    (letters, bytes[..letters].eq_ignore_ascii_case(b"script") && ends_a_name(bytes.get(letters)))
}

/// Where a script's end tag starts, read from just after its start tag, as
/// a browser reads a script's text: the script data states of the HTML
/// tokenizer (WHATWG HTML, "Tokenization", script data state through
/// script data double escape end state). `None` when it never ends.
///
/// Inside `<!--` a script's text is "escaped": `</script>` still ends it,
/// but a `<script>` there makes it "double escaped", and then the next
/// `</script>` only returns it to escaped. So in
/// `<script><!--<script></script>x</script>` the script ends at the second
/// `</script>`, and in `<script><!-- </script>` at the first. A `-->` ends
/// either kind of escape. Each step reads only ASCII, so a byte is read at
/// a time; the spec's less-than, end tag and escape start states are read
/// here as the run of bytes they consume.
fn script_end(contents: &str) -> Option<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        Data,
        Escaped,
        EscapedDash,
        EscapedDashDash,
        DoubleEscaped,
        DoubleEscapedDash,
        DoubleEscapedDashDash,
    }
    use State::*;
    let bytes = contents.as_bytes();
    let mut state = Data;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match (state, byte) {
            (Data, b'<') => match bytes.get(at + 1) {
                // Script data end tag open and end tag name: `</script`
                // followed by white space, `/` or `>` ends the script; any
                // other `</…` is text, read on in script data.
                Some(b'/') => {
                    if letters_spell_script(&bytes[at + 2..]).1 {
                        return Some(at);
                    }
                    at += 2;
                }
                // Script data escape start and escape start dash: `<!--`
                // escapes the text; `<!` or `<!-` followed by anything else
                // is text, and that byte is read again in script data.
                Some(b'!') => {
                    let dashes = bytes[at + 2..].iter().take(2).take_while(|&&next| next == b'-').count();
                    if dashes == 2 {
                        state = EscapedDashDash;
                    }
                    at += 2 + dashes;
                }
                _ => at += 1,
            },
            (Escaped | EscapedDash | EscapedDashDash, b'<') => {
                state = Escaped;
                match bytes.get(at + 1) {
                    // Script data escaped end tag open and name: `</script`
                    // ends the script here too.
                    Some(b'/') => {
                        if letters_spell_script(&bytes[at + 2..]).1 {
                            return Some(at);
                        }
                        at += 2;
                    }
                    // Script data double escape start: `<script` followed
                    // by white space, `/` or `>` double escapes the text.
                    Some(next) if next.is_ascii_alphabetic() => {
                        let (letters, is_script) = letters_spell_script(&bytes[at + 1..]);
                        if is_script {
                            state = DoubleEscaped;
                        }
                        at += 1 + letters;
                    }
                    _ => at += 1,
                }
            }
            (DoubleEscaped | DoubleEscapedDash | DoubleEscapedDashDash, b'<') => {
                state = DoubleEscaped;
                // Script data double escape end: `</script` followed by
                // white space, `/` or `>` returns to escaped text.
                if bytes.get(at + 1) == Some(&b'/') {
                    let (letters, is_script) = letters_spell_script(&bytes[at + 2..]);
                    if is_script {
                        state = Escaped;
                    }
                    at += 2 + letters;
                } else {
                    at += 1;
                }
            }
            (Escaped, b'-') => (state, at) = (EscapedDash, at + 1),
            (EscapedDash | EscapedDashDash, b'-') => (state, at) = (EscapedDashDash, at + 1),
            (DoubleEscaped, b'-') => (state, at) = (DoubleEscapedDash, at + 1),
            (DoubleEscapedDash | DoubleEscapedDashDash, b'-') => (state, at) = (DoubleEscapedDashDash, at + 1),
            (EscapedDashDash | DoubleEscapedDashDash, b'>') => (state, at) = (Data, at + 1),
            (Data, _) => at += 1,
            (Escaped | EscapedDash | EscapedDashDash, _) => (state, at) = (Escaped, at + 1),
            (DoubleEscaped | DoubleEscapedDash | DoubleEscapedDashDash, _) => (state, at) = (DoubleEscaped, at + 1),
        }
    }
    None
}

/// Where the name of the first `<name>` start tag ends; a longer name that
/// begins with it (`<header>` for `head`) is not it. `name` is lower case.
pub(crate) fn start_tag_name_end(document: &str, name: &str) -> Option<usize> {
    tags(document).find(|tag| !tag.is_end && tag.name == name).map(|tag| tag.name_end)
}

/// Where the first `</name>` end tag starts. `name` is lower case.
pub(crate) fn end_tag_start(document: &str, name: &str) -> Option<usize> {
    tags(document).find(|tag| tag.is_end && tag.name == name).map(|tag| tag.start)
}

/// Where the last `</name>` end tag starts. `name` is lower case.
pub(crate) fn last_end_tag_start(document: &str, name: &str) -> Option<usize> {
    tags(document).filter(|tag| tag.is_end && tag.name == name).last().map(|tag| tag.start)
}

/// Whether a page links something as `kind` (`icon`, `stylesheet`): a
/// `link` whose `rel` names it among its words, in any case.
pub(crate) fn links_a(document: &str, kind: &str) -> bool {
    tags(document).any(|tag| {
        !tag.is_end && tag.name == "link" && tag.attribute(document, "rel").is_some_and(|rel| rel.split_ascii_whitespace().any(|word| word.eq_ignore_ascii_case(kind)))
    })
}

/// Where a tag ends, read from just after its `<`: past the `>` that is not
/// inside a quoted value. `None` when it never ends.
pub(crate) fn tag_end(after_open: &str) -> Option<usize> {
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

/// The value of attribute `wanted` in a start tag read from just after its
/// name, in any case: `""` for one written with no value. It is read
/// attribute by attribute as a browser reads it, up to the `>` that is not
/// inside a quoted value, so a value that holds the name (`class="a lang
/// b"`) is not it.
pub(crate) fn attribute<'a>(after_name: &'a str, wanted: &str) -> Option<&'a str> {
    let space = |c: char| c.is_ascii_whitespace();
    let ends_name = |c: char| c.is_ascii_whitespace() || c == '=' || c == '/' || c == '>';
    let mut rest = after_name;
    loop {
        rest = rest.trim_start_matches(|c: char| space(c) || c == '/');
        let first = rest.chars().next()?;
        if first == '>' {
            return None;
        }
        let name_len = match rest.find(ends_name) {
            Some(0) => first.len_utf8(),
            Some(len) => len,
            None => rest.len(),
        };
        let is_wanted = rest[..name_len].eq_ignore_ascii_case(wanted);
        rest = rest[name_len..].trim_start_matches(space);
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start_matches(space);
            (value, rest) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => match after[1..].find(quote) {
                    Some(end) => (&after[1..1 + end], &after[end + 2..]),
                    None => (&after[1..], ""),
                },
                _ => {
                    let end = after.find(|c: char| space(c) || c == '>').unwrap_or(after.len());
                    (&after[..end], &after[end..])
                }
            };
        }
        if is_wanted {
            return Some(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(document: &str) -> Vec<String> {
        tags(document).map(|tag| format!("{}{}", if tag.is_end { "/" } else { "" }, tag.name)).collect()
    }

    #[test]
    fn a_tag_inside_a_script_string_is_the_scripts_text() {
        let page = r#"<!doctype html><script>let s = "<html>"; let t = '</head>';</script><p>x"#;
        assert_eq!(named(page), ["script", "/script", "p"]);
        assert_eq!(start_tag_name_end(page, "html"), None);
        assert_eq!(end_tag_start(page, "head"), None);
        // `</scripts>` is not its end; `</script ` is.
        assert_eq!(named("<script>a</scripts>b</script\n>c<p>"), ["script", "/script", "p"]);
    }

    #[test]
    fn a_tag_inside_a_comment_style_textarea_or_title_is_text() {
        assert_eq!(named("<!-- <html> </head> --><p>"), ["p"]);
        assert_eq!(named("<!--><html><!---><head>"), ["html", "head"], "`<!-->` and `<!--->` are empty comments");
        assert_eq!(named("<style>p::after{content:\"</head>\"}</style></head>"), ["style", "/style", "/head"]);
        assert_eq!(named("<textarea><html></textarea><title>a <b> c</title>"), ["textarea", "/textarea", "title", "/title"]);
        assert_eq!(named("<?xml x?><!DOCTYPE html></1><a"), Vec::<String>::new(), "a tag that never ends is not one");
        assert_eq!(named("a < b <p>"), ["p"]);
        // A comment or a script that never ends holds the rest of the page.
        assert_eq!(named("<!-- <html>"), Vec::<String>::new());
        assert_eq!(named("<script><html>"), ["script"]);
    }

    /// Where each script ends, as a browser's tokenizer reads its text
    /// (WHATWG HTML, the script data states): the page, then the place of
    /// the `<` of the `</script>` that ends the script, or `None` when the
    /// script holds the rest of the page.
    #[test]
    fn a_script_ends_where_a_browser_ends_it_through_its_escaped_text() {
        let cases: &[(&str, Option<&str>)] = &[
            // Inside `<!--`, `</script>` still ends the script.
            ("<script><!-- </script><p>", Some("</script><p>")),
            // A `<script>` there double escapes it: the next `</script>`
            // only undoes that, and the one after ends the script.
            ("<script><!--<script></script>x</script><p>", Some("</script><p>")),
            ("<script><!--<SCRIPT >a</Script\t>b</SCRIPT/><p>", Some("</SCRIPT/><p>")),
            // #1294's case: the escape is inside a string.
            ("<script>let s = \"<!--<script>\"; let t = \"</script><html>\";</script><p>", Some("</script><p>")),
            // Double escaped with no second end: the rest of the page.
            ("<script><!--<script></script><p>", None),
            // `-->` ends either escape.
            ("<script><!--<script>--></script><p>", Some("</script><p>")),
            ("<script><!--<script></script>--></script><p>", Some("</script><p>")),
            ("<script><!----><script></script><p>", Some("</script><p>")),
            ("<script><!--><script></script><p>", Some("</script><p>")),
            ("<script><!---><script></script><p>", Some("</script><p>")),
            // `- ->` and `--!>` do not end an escape.
            ("<script><!--<script>- ->--!></script>x</script><p>", Some("</script><p>")),
            // Not an escape: `<!-` with one dash, `<!` alone.
            ("<script><!-<script></script><p>", Some("</script><p>")),
            ("<script><!<script></script><p>", Some("</script><p>")),
            // Not a double escape: `<scripts>`, `<script` with no end, a
            // `<script>` outside `<!--`, a `<script>` after `-->`.
            ("<script><!--<scripts></script><p>", Some("</script><p>")),
            ("<script><!--<script1></script><p>", Some("</script><p>")),
            ("<script><script></script><p>", Some("</script><p>")),
            ("<script><!-- --><script></script><p>", Some("</script><p>")),
            // Double escaped, `</scripts>` and `</script1>` are not its end.
            ("<script><!--<script></scripts></script1></script>a</script><p>", Some("</script><p>")),
            // Escaped, an end tag that is not the script's is text.
            ("<script><!--</head></scripts></script><p>", Some("</script><p>")),
            // A `<` and dashes at the very end of the page.
            ("<script><!--<script>-", None),
            ("<script><!--<", None),
            ("<script></script", None),
        ];
        for (page, end) in cases {
            let script = tags(page).find(|tag| tag.name == "script" && tag.is_end).map(|tag| tag.start);
            let expected = end.map(|end| page.len() - end.len());
            assert_eq!(script, expected, "{page}");
            if end.is_some() {
                assert_eq!(named(page), ["script", "/script", "p"], "{page}");
            }
        }
        // A tag inside an escaped script is not the page's.
        let page = "<script>let s = \"<!--<script>\"; let t = \"</script><html><style></head>\";</script></head>";
        assert_eq!(start_tag_name_end(page, "html"), None);
        assert_eq!(start_tag_name_end(page, "style"), None);
        assert_eq!(end_tag_start(page, "head"), Some(page.len() - "</head>".len()));
        // A style's text has no escapes: its first `</style>` ends it.
        assert_eq!(named("<style><!--<script></style><p>"), ["style", "/style", "p"]);
    }

    #[test]
    fn a_tag_is_read_in_any_case() {
        assert_eq!(named("<SCRIPT>let s = '<html>';</SCRIPT><STYLE>p{}</Style></HEAD>"), ["script", "/script", "style", "/style", "/head"]);
        assert_eq!(end_tag_start("<title>x</title></HEAD>", "head"), Some(16));
        assert_eq!(start_tag_name_end("<STYLE>", "style"), Some(6));
        assert_eq!(last_end_tag_start("</body><script>'</body>'</script></BODY>", "body"), Some(33));
    }

    #[test]
    fn a_longer_name_is_not_the_one_asked_for() {
        assert_eq!(start_tag_name_end("<header><html-card><head>", "head"), Some(24));
        assert_eq!(end_tag_start("</header></head>", "head"), Some(9));
    }

    #[test]
    fn a_tags_attributes_are_read_as_a_browser_reads_them() {
        assert!(links_a(r#"<LINK REL="Shortcut Icon" href="/a.png">"#, "icon"));
        assert!(links_a("<link rel=stylesheet href=/a.css>", "stylesheet"));
        assert!(!links_a(r#"<link rel="apple-touch-icon"><script>"<link rel=icon>"</script>"#, "icon"));
        assert!(!links_a(r#"<link data-rel="icon">"#, "icon"));
        let page = r#"<html data-note="a > b" LANG='de'>"#;
        let html = tags(page).next().expect("a tag");
        assert_eq!(html.attribute(page, "lang"), Some("de"));
        assert_eq!(html.attribute(page, "class"), None);
    }
}
