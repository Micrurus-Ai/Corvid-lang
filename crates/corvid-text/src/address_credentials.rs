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
/// that differs, decoded, since a library may print either. A PostgreSQL
/// address may also be written as settings, `host=db user=app
/// password=...` ([`password_settings`]).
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
    found.extend(password_settings(text));
    found
}

/// The passwords in `text`, when the whole of it is a PostgreSQL address
/// written as settings: `name=value`, separated by white space, a value
/// that holds any in single quotes, and a backslash before a character that
/// is meant as it is. A text is one when each part of it is a setting and one
/// of them says where or who, so a sentence that says `password=` is not.
///
/// `passfile` names a file and is no secret; `sslpassword` is one. As in an
/// address with slashes, a password that another setting also holds is left
/// out. Each is given as its characters are, and as written where a
/// backslash makes that another text.
fn password_settings(text: &str) -> Vec<String> {
    let Some(settings) = connection_settings(text) else { return Vec::new() };
    if !settings.iter().any(|(name, ..)| matches!(*name, "host" | "hostaddr" | "user" | "dbname")) {
        return Vec::new();
    }
    let is_password = |name: &str| matches!(name, "password" | "sslpassword");
    let mut found = Vec::new();
    for (name, value, written) in &settings {
        let written_elsewhere = settings.iter().any(|(other, held, _)| !is_password(other) && held.contains(value.as_str()));
        if !is_password(name) || value.is_empty() || written_elsewhere {
            continue;
        }
        found.push(value.clone());
        if written != value {
            found.push(written.to_string());
        }
    }
    found
}

/// Each setting of `text`: its name, its value, and the value as written,
/// without its quotes. `None` when a part of it is no setting.
fn connection_settings(text: &str) -> Option<Vec<(&str, String, &str)>> {
    let mut settings = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('=')?;
        let name = name.trim_end();
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
            return None;
        }
        let after = after.trim_start();
        let quoted = after.starts_with('\'');
        let body = if quoted { &after[1..] } else { after };
        let (mut value, mut end, mut escaped) = (String::new(), None, false);
        for (at, character) in body.char_indices() {
            if escaped {
                value.push(character);
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if (quoted && character == '\'') || (!quoted && character.is_whitespace()) {
                end = Some(at);
                break;
            } else {
                value.push(character);
            }
        }
        // A quote that never closes is no setting.
        if quoted && end.is_none() {
            return None;
        }
        let end = end.unwrap_or(body.len());
        settings.push((name, value, &body[..end]));
        rest = body[end..].strip_prefix('\'').filter(|_| quoted).unwrap_or(&body[end..]).trim_start();
    }
    Some(settings)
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

    #[test]
    fn a_postgresql_address_written_as_settings_holds_its_password() {
        let found = |text: &str| address_credentials(text, &|_| false);
        assert_eq!(found("host=db.example port=5432 user=app password=fake-password dbname=orders"), ["fake-password"]);
        assert_eq!(found("host = db password = 'fake pass\\'word' user = app"), ["fake pass'word", "fake pass\\'word"]);
        assert_eq!(found("dbname=orders password=fake\\ password\n"), ["fake password", "fake\\ password"]);
        assert_eq!(found("host=db password=fake-password sslpassword=fake-second passfile=/etc/pg"), ["fake-password", "fake-second"]);
        for none in [
            // Public in the address itself.
            "host=localhost user=postgres password=postgres dbname=app",
            "host=db user=app password='' dbname=orders",
            // Not an address: no place and no person, or not only settings.
            "password=fake-password",
            "set password=fake-password and user=app",
            "host=db password='never closed",
            "",
        ] {
            assert!(found(none).is_empty(), "{none}");
        }
    }
}
