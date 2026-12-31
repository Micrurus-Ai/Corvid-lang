//! What a library's error says, as Corvid prints it, and the credentials
//! an address holds.
//!
//! The HTTP and database libraries write the address they were given into
//! their errors. An address can hold a credential: a password before the
//! host (`postgres://app:password@db/app`), or a key in the query
//! (`https://api.example/v1?key=...`). Such an error becomes a message a
//! person reads, a log line, a server's answer and a trace's recorded
//! failure, so it is never printed as the library wrote it.
//! [`message`] is the one way a library's error becomes text. It is here,
//! in a crate that depends on no library, so the runtime, the command
//! line and the connectors all call the same function.
//!
//! The rule is about the shape of an address, never about a name. In an
//! address `scheme://user:password@host/path?query#fragment`:
//!
//! - the scheme, host, port and path stay, because they tell the person
//!   debugging which server was called;
//! - the user name and password go, and so do the query and the fragment.
//!
//! An address ends at white space, a double quote, a backtick, `<` or
//! `>`: none of them can be written in an address without being encoded.
//! The user name and password are whatever stands before the last `@`
//! that comes before the first `/`, `?` or `#`, as the libraries read it.

use std::borrow::Cow;
use std::fmt::Display;

/// What replaces a password inside an address that is otherwise kept.
pub const REDACTED: &str = "<redacted>";

/// The text of `error`, a library's error, with every address in it
/// shown without its user name, password, query and fragment.
pub fn message(error: &dyn Display) -> String {
    addresses_without_credentials(&error.to_string()).into_owned()
}

/// `text` with every address in it shown without its user name,
/// password, query and fragment. Borrowed when nothing was removed.
pub fn addresses_without_credentials(text: &str) -> Cow<'_, str> {
    rewrite(text, |address, out| {
        if address.userinfo.is_none() && address.query.is_none() && address.fragment.is_none() {
            return false;
        }
        out.push_str(address.scheme_and_slashes);
        out.push_str(address.host);
        out.push_str(address.path);
        true
    })
}

/// `text` with the password of every address in it replaced by
/// [`REDACTED`], everything else kept: what a record of a value holds.
/// `None` when no address in it has a password.
pub fn address_passwords_redacted(text: &str) -> Option<String> {
    match rewrite(text, |address, out| {
        let Some((user, password)) = address.userinfo.and_then(|userinfo| userinfo.split_once(':')) else { return false };
        if password.is_empty() || password == REDACTED {
            return false;
        }
        out.push_str(address.scheme_and_slashes);
        out.push_str(user);
        out.push(':');
        out.push_str(REDACTED);
        out.push('@');
        out.push_str(address.host);
        out.push_str(address.path);
        if let Some(query) = address.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = address.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        true
    }) {
        Cow::Owned(replaced) => Some(replaced),
        Cow::Borrowed(_) => None,
    }
}

/// One address found in a text, in its parts as written.
pub(crate) struct Address<'a> {
    /// Where the address starts and ends in the text.
    start: usize,
    end: usize,
    /// `https://`
    pub(crate) scheme_and_slashes: &'a str,
    /// What stands before the `@`, without it.
    pub(crate) userinfo: Option<&'a str>,
    /// The host and port.
    pub(crate) host: &'a str,
    /// The path, with its leading `/`; empty when there is none.
    pub(crate) path: &'a str,
    /// The query, without its `?`.
    pub(crate) query: Option<&'a str>,
    /// The fragment, without its `#`.
    fragment: Option<&'a str>,
}

fn ends_an_address(c: char) -> bool {
    c.is_whitespace() || c.is_control() || matches!(c, '"' | '`' | '<' | '>')
}

/// Where the address whose `://` ends at `after` ends. A part already
/// replaced by [`REDACTED`] is inside it: read as its end, a password that
/// stands after a replaced user name was left as it was.
fn end_of_address(text: &str, after: usize) -> usize {
    let mut from = after;
    while let Some(at) = text[from..].find(ends_an_address).map(|at| at + from) {
        if !text[at..].starts_with(REDACTED) {
            return at;
        }
        from = at + REDACTED.len();
    }
    text.len()
}

pub(crate) fn addresses(text: &str) -> Vec<Address<'_>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("://").map(|at| at + from) {
        let after = at + 3;
        let scheme_start = text[from..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
            .last()
            .map(|(index, _)| index + from);
        let Some(start) = scheme_start.filter(|start| text[*start..].starts_with(|c: char| c.is_ascii_alphabetic())) else {
            from = after;
            continue;
        };
        let mut end = end_of_address(text, after);
        // An address a library wrote in brackets or quotes of its own,
        // `(https://...)` or `'https://...'`, ends before the closing one.
        // A password may hold the same character, so the closing one is
        // the last, and only when no `@` follows it.
        for (open, close) in [('(', ')'), ('\'', '\''), ('[', ']')] {
            if !text[..start].ends_with(open) {
                continue;
            }
            if let Some(closing) = text[after..end].rfind(close).map(|closing| closing + after) {
                if !text[closing..end].contains('@') {
                    end = closing;
                }
            }
        }
        let rest = &text[after..end];
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (userinfo, host) = match rest[..authority_end].rfind('@') {
            Some(at_sign) => (Some(&rest[..at_sign]), &rest[at_sign + 1..authority_end]),
            None => (None, &rest[..authority_end]),
        };
        let tail = &rest[authority_end..];
        let (before_fragment, fragment) = match tail.split_once('#') {
            Some((before, fragment)) => (before, Some(fragment)),
            None => (tail, None),
        };
        let (path, query) = match before_fragment.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (before_fragment, None),
        };
        found.push(Address { start, end, scheme_and_slashes: &text[start..after], userinfo, host, path, query, fragment });
        from = end.max(after);
    }
    found
}

/// `text` with each address `write` chooses to rewrite replaced by what
/// it wrote; `write` answers `false` to keep an address as it is.
fn rewrite<'a>(text: &'a str, write: impl Fn(&Address<'a>, &mut String) -> bool) -> Cow<'a, str> {
    if !text.contains("://") {
        return Cow::Borrowed(text);
    }
    let mut out = String::new();
    let mut copied = 0;
    let mut changed = false;
    for address in addresses(text) {
        out.push_str(&text[copied..address.start]);
        if write(&address, &mut out) {
            changed = true;
        } else {
            out.push_str(&text[address.start..address.end]);
        }
        copied = address.end;
    }
    if !changed {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "fake-password-for-a-test";
    const KEY: &str = "fake-key-for-a-test";

    #[test]
    fn a_library_error_keeps_the_host_and_path_and_loses_the_credentials() {
        let written = format!("error sending request for url (https://someone:{PASSWORD}@127.0.0.1:1/v1/items?api_key={KEY}&page=2#part): connection refused");
        let shown = message(&written);
        assert_eq!(shown, "error sending request for url (https://127.0.0.1:1/v1/items): connection refused");
    }

    #[test]
    fn every_address_in_a_text_is_stripped_whatever_its_scheme() {
        let written = format!("first postgres://app:{PASSWORD}@db.example:5432/orders then `redis://:{PASSWORD}@cache.example/0` and wss://live.example/feed?token={KEY}");
        let shown = addresses_without_credentials(&written);
        assert_eq!(shown, "first postgres://db.example:5432/orders then `redis://cache.example/0` and wss://live.example/feed");
    }

    #[test]
    fn a_password_holding_characters_an_address_allows_is_removed_whole() {
        for password in ["pa'ss(fake)word", "p@ss-fake-word", "fake:pass:word"] {
            let written = format!("cannot reach 'https://user:{password}@example.com/a': refused");
            let shown = addresses_without_credentials(&written);
            assert_eq!(shown, "cannot reach 'https://example.com/a': refused", "a password of this shape was not removed whole");
        }
    }

    #[test]
    fn text_without_a_credential_is_returned_as_it_is() {
        for text in ["no address here", "see https://example.com/users/a@b.example for more", "a :// b", "ratio 3://4"] {
            assert!(matches!(addresses_without_credentials(text), Cow::Borrowed(_)), "{text}");
            assert_eq!(address_passwords_redacted(text), None, "{text}");
        }
    }

    #[test]
    fn a_record_keeps_the_address_and_replaces_only_the_password() {
        let written = format!("postgres://app:{PASSWORD}@db.example/orders?sslmode=require");
        assert_eq!(address_passwords_redacted(&written).as_deref(), Some("postgres://app:<redacted>@db.example/orders?sslmode=require"));
        // Replacing it again changes nothing, so a record is read as it is.
        assert_eq!(address_passwords_redacted("postgres://app:<redacted>@db.example/orders"), None);
        // A user name alone is not a password.
        assert_eq!(address_passwords_redacted("postgres://app@db.example/orders"), None);
        // A user name replaced before does not end the address.
        assert_eq!(
            address_passwords_redacted("at postgres://<redacted>:fake-unseen-password@db.example/orders now").as_deref(),
            Some("at postgres://<redacted>:<redacted>@db.example/orders now")
        );
    }
}
