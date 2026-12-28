//! The one way an error from the HTTP library or the database driver
//! becomes text in the runtime.
//!
//! A library writes the address it was given into its error, and an
//! address can hold a password or a key. [`message`] shows each address
//! with its host and path and without its user name, password and query
//! (the rule is `corvid_text::library_error`, which the connectors call
//! too), and then replaces every secret this process knows it holds.
//!
//! No call formats such an error itself. The test
//! `every_library_error_is_made_by_one_constructor.rs` reads the source
//! of every crate and fails on one that does.

use std::fmt::Display;

/// The text of `error`, a library's error, safe to put in a message, a
/// log line, a server's answer or a trace.
pub fn message(error: &dyn Display) -> String {
    crate::redact::of_the_process().redact_within(&corvid_text::library_error::message(error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_error_loses_its_address_credentials_and_every_known_secret() {
        crate::known_secrets::note("fake-secret-a-library-echoed");
        let written = "error sending request for url (https://someone:fake-password-for-a-test@api.example/v1/items?api_key=fake-key-for-a-test): the server said fake-secret-a-library-echoed";
        assert_eq!(message(&written), "error sending request for url (https://api.example/v1/items): the server said <redacted>");
    }
}
