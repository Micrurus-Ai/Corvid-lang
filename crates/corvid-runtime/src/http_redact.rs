//! An outgoing request's address as Corvid prints it: without its query,
//! fragment or credentials.
//!
//! A provider may take its key in the address (Gemini's `?key=`), and an
//! address a developer writes (an OpenAI-compatible server, `OLLAMA_BASE_URL`,
//! an MCP server's `url`) may carry a token in its query or a password
//! before its host. These are the forms for an address the runtime holds
//! as an address. An address inside a library's error is stripped by the
//! one function that makes such an error into text,
//! [`crate::library_error::message`], under the same rule.

/// `url` without its query, fragment, user name or password.
pub(crate) fn address_without_secrets(url: &reqwest::Url) -> reqwest::Url {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

/// An address written as text (a configured base address), stripped the
/// same way. Text that is not an address is shown as `<address>`, since it
/// cannot be told what part of it is secret.
pub(crate) fn printable_address(address: &str) -> String {
    match reqwest::Url::parse(address) {
        Ok(url) => address_without_secrets(&url).as_str().trim_end_matches('/').to_string(),
        Err(_) => "<address>".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_loses_its_query_and_credentials() {
        let url = reqwest::Url::parse("https://someone:fake-password@models.example/v1/x?key=fake-key#part").unwrap();
        assert_eq!(address_without_secrets(&url).as_str(), "https://models.example/v1/x");
        assert_eq!(printable_address("https://someone:fake-password@models.example/v1?token=fake-token"), "https://models.example/v1");
        assert_eq!(printable_address("not an address with fake-token"), "<address>");
    }
}
