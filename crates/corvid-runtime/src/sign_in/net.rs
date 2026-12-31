//! The production [`ProviderGateway`] (slice 52e) — real HTTPS to the
//! provider's token and user endpoints via `reqwest`.
//!
//! Kept behind the same trait the resolver uses, so tests swap in a mock
//! and never touch the network. All requests are form/JSON over TLS; the
//! client secret travels only in the server-to-server token POST, never
//! to the browser.

use reqwest::blocking::Client;

use super::identity::{ProviderGateway, RefreshFailure, TokenExchange, TokenResponse};
use super::provider::OAuthProviderConfig;

/// A `ProviderGateway` backed by a blocking `reqwest` client. Handlers
/// call it inside `spawn_blocking`.
pub struct HttpProviderGateway {
    client: Client,
}

impl HttpProviderGateway {
    /// The gateway, trusting the certificate authorities `trust` names
    /// besides the built-in roots: a company's own identity provider
    /// signed by its own authority.
    pub fn new(trust: &crate::http_trust::HttpTrust) -> Result<Self, String> {
        let client = trust
            .blocking_client_builder()
            .user_agent("corvid-serve")
            .build()
            .map_err(|e| format!("failed to build http client: {}", crate::library_error::message(&e)))?;
        Ok(Self { client })
    }
}

impl ProviderGateway for HttpProviderGateway {
    fn exchange_code(
        &self,
        config: &OAuthProviderConfig,
        exchange: &TokenExchange<'_>,
    ) -> Result<TokenResponse, String> {
        let form = [
            ("grant_type", "authorization_code"),
            ("code", exchange.code),
            ("redirect_uri", exchange.redirect_uri),
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
            ("code_verifier", exchange.pkce_verifier),
        ];
        let response = self
            .client
            .post(&config.token_url)
            // Ask non-conforming providers (github) for JSON rather than
            // their default form-encoded body.
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&form)
            .send()
            .map_err(|e| format!("token exchange request failed: {}", crate::library_error::message(&e)))?;
        if !response.status().is_success() {
            return Err(format!(
                "token endpoint returned status {}",
                response.status().as_u16()
            ));
        }
        let body: serde_json::Value = response
            .json()
            .map_err(|e| format!("token endpoint returned a non-JSON body: {}", crate::library_error::message(&e)))?;
        let access_token = body
            .get("access_token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let id_token = body
            .get("id_token")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        Ok(token_response(&body, access_token, id_token))
    }

    /// `grant_type=refresh_token` at the token endpoint (user credentials
    /// C3b). A 400 or 401 is the provider refusing the refresh token, which
    /// will not work again; anything else is a provider that could not
    /// answer now.
    fn refresh(&self, config: &OAuthProviderConfig, refresh_token: &str) -> Result<TokenResponse, RefreshFailure> {
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
        ];
        let response = self
            .client
            .post(&config.token_url)
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&form)
            .send()
            .map_err(|e| RefreshFailure::Unavailable(format!("token refresh request failed: {}", crate::library_error::message(&e))))?;
        let status = response.status().as_u16();
        if matches!(status, 400 | 401) {
            return Err(RefreshFailure::Refused(format!("the token endpoint refused the refresh (status {status})")));
        }
        if !response.status().is_success() {
            return Err(RefreshFailure::Unavailable(format!("the token endpoint returned status {status}")));
        }
        let body: serde_json::Value = response
            .json()
            .map_err(|e| RefreshFailure::Unavailable(format!("the token endpoint returned a non-JSON body: {}", crate::library_error::message(&e))))?;
        // GitHub answers a refused refresh with 200 and an `error` field.
        if let Some(error) = body.get("error").and_then(|v| v.as_str()) {
            return Err(RefreshFailure::Refused(format!("the token endpoint refused the refresh: {error}")));
        }
        let access_token = body.get("access_token").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        if access_token.trim().is_empty() {
            return Err(RefreshFailure::Unavailable("the token endpoint returned no access_token".into()));
        }
        Ok(token_response(&body, access_token, None))
    }

    fn fetch_userinfo(
        &self,
        userinfo_url: &str,
        access_token: &str,
    ) -> Result<serde_json::Value, String> {
        let response = self
            .client
            .get(userinfo_url)
            .bearer_auth(access_token)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .map_err(|e| format!("userinfo request failed: {}", crate::library_error::message(&e)))?;
        if !response.status().is_success() {
            return Err(format!(
                "userinfo endpoint returned status {}",
                response.status().as_u16()
            ));
        }
        response
            .json()
            .map_err(|e| format!("userinfo endpoint returned a non-JSON body: {}", crate::library_error::message(&e)))
    }
}

/// The token endpoint's answer, reduced to what sign-in and a refresh use.
fn token_response(body: &serde_json::Value, access_token: String, id_token: Option<String>) -> TokenResponse {
    TokenResponse {
        access_token,
        id_token,
        expires_in: body.get("expires_in").and_then(|v| v.as_u64()),
        refresh_token: body.get("refresh_token").and_then(|v| v.as_str()).map(str::to_string),
    }
}
