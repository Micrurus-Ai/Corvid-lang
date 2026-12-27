//! An outgoing request's address as Corvid prints it: without its query,
//! fragment or credentials.
//!
//! A provider may take its key in the address (Gemini's `?key=`), and an
//! address a developer writes (an OpenAI-compatible server, `OLLAMA_BASE_URL`,
//! an MCP server's `url`) may carry a token in its query or a password
//! before its host. reqwest puts the whole address in every error it
//! makes, and those errors become messages a person reads, a log line and
//! a trace's recorded failure. Every model, embedding, speech, image,
//! transcription and MCP error passes through here first, so the one rule
//! is kept in one place.

/// `url` without its query, fragment, user name or password.
pub(crate) fn address_without_secrets(url: &reqwest::Url) -> reqwest::Url {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

/// `error` with the address it names stripped as
/// [`address_without_secrets`] strips it, ready to print.
pub(crate) fn redacted(error: reqwest::Error) -> reqwest::Error {
    match error.url().map(address_without_secrets) {
        Some(url) => error.with_url(url),
        None => error,
    }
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
