//! The credentials an address holds, to be replaced wherever they appear
//! in a text, by the address rule of [`crate::library_error`].
//!
//! Apart from that module because it decodes what it finds
//! ([`crate::url_component`]): `library_error.rs` reads nothing outside its
//! own file. This file reads only those two, so `corvid build` writes all
//! three into the server it generates as they are, and its parent finds an
//! address's credentials by the rule the runtime does.

use crate::library_error::addresses;

/// The credentials the addresses in `text` hold, to be replaced wherever
/// they appear: each password, and the value of each query parameter
/// `is_secret_name` says holds one. Each is given as written and, where
/// that differs, decoded, since a library may print either.
///
/// A password that is also written elsewhere in its own address, as the
/// user name, the scheme, the host or part of the path
/// (`postgres://postgres:postgres@localhost/app`), is left out: it is
/// public in the address itself, and replacing it wherever it appears
/// would replace those words in every message. Inside an address it is
/// still replaced, by its position ([`crate::library_error::address_passwords_redacted`]).
pub fn address_credentials(text: &str, is_secret_name: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut keep = |written: &str| {
        if written.is_empty() {
            return;
        }
        found.push(written.to_string());
        if let Ok(decoded) = crate::url_component::decode_url_component(written) {
            if decoded != written {
                found.push(decoded);
            }
        }
    };
    for address in addresses(text) {
        if let Some((user, password)) = address.userinfo.and_then(|userinfo| userinfo.split_once(':')) {
            let written_elsewhere = [address.scheme_and_slashes, user, address.host, address.path].iter().any(|part| part.contains(password));
            if !written_elsewhere {
                keep(password);
            }
        }
        for pair in address.query.unwrap_or("").split('&') {
            if let Some((name, value)) = pair.split_once('=') {
                if is_secret_name(name) {
                    keep(value);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "fake-key-for-a-test";

    #[test]
    fn the_credentials_of_an_address_are_its_password_and_the_named_query_values() {
        let written = format!("https://someone:fake%2Dpassword@example.com/x?api_key={KEY}&page=2");
        let found = address_credentials(&written, &|name| name == "api_key");
        assert_eq!(found, ["fake%2Dpassword", "fake-password", KEY]);
        assert!(address_credentials("https://example.com/x?page=2", &|_| false).is_empty());
        // A password that is the address's own user name is not one to replace everywhere.
        assert!(address_credentials("postgres://postgres:postgres@localhost:5432/app", &|_| false).is_empty());
    }
}
