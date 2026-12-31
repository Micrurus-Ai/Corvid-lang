//! `corvid connectors oauth init|rotate` — OAuth2 lifecycle.
//!
//! `init` constructs a provider authorization URL with PKCE
//! parameters (state, code verifier, code challenge); the operator
//! opens the URL in a browser, completes the consent dance, and
//! the redirect handler exchanges the returned code for tokens.
//!
//! `rotate` force-refreshes a pair the operator holds against the
//! provider's token endpoint. It reads the pair and the client's secret
//! from the environment, under the names `connectors run` reads, and
//! writes the new pair to a file only the operator can read. No token
//! or secret is taken as an argument, where other users of the computer
//! could see it in the list of running programs, or printed.

use anyhow::{anyhow, Result};
use corvid_connector_runtime::{
    BearerTokenResolver, InMemoryOAuth2Store, OAuth2RefreshHook, OAuth2RefreshResolver,
    OAuth2Tokens, ReqwestRefreshHook,
};
use corvid_runtime::private_file::PrivateFile;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use super::run::oauth_env_name;

use super::support::{pkce_code_challenge, random_b64url_bytes, url_encode};

#[derive(Debug, Clone, PartialEq)]
pub struct OauthInitOutput {
    pub provider: String,
    pub state: String,
    pub authorization_url: String,
    pub code_verifier: String,
    pub code_challenge: String,
}

#[derive(Debug, Clone)]
pub struct OauthInitArgs {
    pub provider: String,
    pub client_id: String,
    pub redirect_uri: Option<String>,
    pub scopes: Vec<String>,
}

/// Initiate an OAuth2 PKCE authorization flow. Generates a state,
/// code verifier, and code challenge; constructs the provider's
/// authorization URL with the corvid-supplied callback. The state
/// is what the caller must persist (Phase 39 oauth_state path
/// records this); the URL is what the user opens in a browser.
pub fn run_oauth_init(args: OauthInitArgs) -> Result<OauthInitOutput> {
    let provider = args.provider.to_lowercase();
    let (auth_endpoint, default_scopes) = match provider.as_str() {
        "gmail" => (
            "https://accounts.google.com/o/oauth2/v2/auth",
            vec![
                "https://www.googleapis.com/auth/gmail.readonly",
                "https://www.googleapis.com/auth/gmail.compose",
                "https://www.googleapis.com/auth/gmail.send",
            ],
        ),
        "slack" => (
            "https://slack.com/oauth/v2/authorize",
            vec!["channels:history", "channels:read", "chat:write"],
        ),
        "ms365" => (
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            vec!["Mail.Read", "Mail.Send", "Calendars.Read"],
        ),
        other => {
            return Err(anyhow!(
                "unknown provider `{other}`; expected gmail|slack|ms365"
            ))
        }
    };
    let scopes: Vec<String> = if args.scopes.is_empty() {
        default_scopes.iter().map(|s| s.to_string()).collect()
    } else {
        args.scopes
    };

    let state = random_b64url_bytes(16);
    let code_verifier = random_b64url_bytes(32);
    let code_challenge = pkce_code_challenge(&code_verifier);

    let redirect = args
        .redirect_uri
        .unwrap_or_else(|| "http://localhost:8765/oauth/callback".to_string());
    let scope_param = scopes.join(" ");
    let authorization_url = format!(
        "{auth}?response_type=code&client_id={cid}&redirect_uri={ru}&scope={sc}&state={st}&code_challenge={cc}&code_challenge_method=S256",
        auth = auth_endpoint,
        cid = url_encode(&args.client_id),
        ru = url_encode(&redirect),
        sc = url_encode(&scope_param),
        st = state,
        cc = code_challenge,
    );

    Ok(OauthInitOutput {
        provider,
        state,
        authorization_url,
        code_verifier,
        code_challenge,
    })
}

/// What `connectors oauth rotate` was given. The three secrets are set
/// only by the old flags, which keep working with a warning for the
/// period `docs/stability.md` gives; otherwise they come from the
/// environment.
#[derive(Debug, Clone, Default)]
pub struct OauthRotateArgs {
    pub provider: String,
    pub token_id: String,
    pub out: Option<PathBuf>,
    pub client_id: Option<String>,
    pub old_access_token: Option<String>,
    pub old_refresh_token: Option<String>,
    pub old_client_secret: Option<String>,
}

/// The refresh hook for a provider, given its client id and secret:
/// the provider's own token endpoint in the command, a stand-in in tests.
pub type RefreshHookFor<'a> =
    &'a dyn Fn(&str, String, String) -> Result<Arc<dyn OAuth2RefreshHook>>;

/// The provider's real token endpoint.
pub fn provider_refresh_hook(provider: &str, client_id: String, client_secret: String) -> Result<Arc<dyn OAuth2RefreshHook>> {
    let hook = match provider {
        "gmail" => ReqwestRefreshHook::google(client_id, client_secret),
        "slack" => ReqwestRefreshHook::slack(client_id, client_secret),
        other => return Err(anyhow!("unknown provider `{other}`; expected gmail|slack")),
    };
    Ok(Arc::new(hook.map_err(|e| anyhow!("oauth refresh hook init failed: {e}"))?))
}

/// Force-rotate an OAuth2 token and put the new pair where the operator
/// said. `env` reads an environment variable; `hook_for` makes the
/// refresh hook. What a person reads goes to `stdout` and `stderr`, and
/// neither ever holds a token or a secret, except the old form's printed
/// pair, kept for callers that read it until the flags are removed.
pub fn run_oauth_rotate(
    args: OauthRotateArgs,
    env: &dyn Fn(&str) -> Option<String>,
    hook_for: RefreshHookFor<'_>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<u8> {
    let provider = args.provider.to_lowercase();
    if provider != "gmail" && provider != "slack" {
        return Err(anyhow!("unknown provider `{provider}`; expected gmail|slack"));
    }
    let mut used_old_flags = false;
    let mut credential = |flag: &str, what: &str, given: Option<String>| -> Result<String> {
        let name = oauth_env_name(&provider, what);
        if let Some(value) = given {
            used_old_flags = true;
            writeln!(
                stderr,
                "warning: `{flag}` puts the value where other users of this computer can see it, in the list of running programs and in your shell's history. Set `{name}` instead; the flag still works for now and will be removed."
            )?;
            return Ok(value);
        }
        env(&name).ok_or_else(|| anyhow!("rotating a {provider} token needs `{name}` set in the environment"))
    };
    let access_token = credential("--access-token", "ACCESS_TOKEN", args.old_access_token)?;
    let refresh_token = credential("--refresh-token", "REFRESH_TOKEN", args.old_refresh_token)?;
    let client_secret = credential("--client-secret", "CLIENT_SECRET", args.old_client_secret)?;
    // Before the refresh: a provider may retire the old refresh token when
    // it issues a new one, so a pair with nowhere to go would be lost.
    if args.out.is_none() && !used_old_flags {
        return Err(anyhow!(
            "say where the new tokens go: `--out <file>` writes them to a file only you can read"
        ));
    }
    let client_id = match args.client_id {
        Some(id) => id,
        None => {
            let name = oauth_env_name(&provider, "CLIENT_ID");
            env(&name).ok_or_else(|| anyhow!("rotating a {provider} token needs `--client-id` or `{name}` set in the environment"))?
        }
    };

    // Made before the refresh too, for the same reason: a file that cannot
    // be written is found while the old pair still works.
    let place = match &args.out {
        Some(out) => Some(PrivateFile::beside(out).map_err(|e| anyhow!("{e}. Nothing was refreshed: the old tokens are as they were"))?),
        None => None,
    };

    let store = Arc::new(InMemoryOAuth2Store::new());
    // Expired now, so the resolver must refresh.
    store.seed(args.token_id.clone(), OAuth2Tokens { access_token, refresh_token, expires_at_ms: 0 });
    let resolver = OAuth2RefreshResolver::new(store.clone(), hook_for(&provider, client_id, client_secret)?);
    let new_access = resolver.resolve_bearer(&args.token_id).map_err(|e| anyhow!("refresh failed: {e}"))?;
    let snapshot = store.snapshot(&args.token_id).ok_or_else(|| anyhow!("token gone after refresh"))?;
    let pair = serde_json::json!({
        "provider": provider,
        "token_id": args.token_id,
        "access_token": new_access,
        "refresh_token": snapshot.refresh_token,
        "expires_at_ms": snapshot.expires_at_ms,
    });

    match args.out.zip(place) {
        Some((out, place)) => {
            let text = serde_json::to_string_pretty(&pair)? + "\n";
            place
                .put(text.as_bytes())
                .map_err(|e| anyhow!("{provider} gave new tokens, and may no longer take the old ones, but {e}"))?;
            writeln!(
                stdout,
                "rotated the {provider} token `{}`; the new pair is in {}, which only you can read",
                args.token_id,
                out.display()
            )?;
        }
        // Only the old flags reach here without `--out`: refused above otherwise.
        None => {
            writeln!(
                stderr,
                "warning: printing the new tokens is kept only for the old flags; pass `--out <file>` to have them written to a file only you can read"
            )?;
            let mut printed = pair;
            if let Some(fields) = printed.as_object_mut() {
                fields.remove("token_id");
            }
            writeln!(stdout, "{}", serde_json::to_string_pretty(&printed)?)?;
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slice 41L: `connectors oauth init gmail` produces a valid
    /// authorization URL with PKCE parameters and a freshly
    /// generated state + code_verifier.
    #[test]
    fn oauth_init_gmail_emits_pkce_authorization_url() {
        let args = OauthInitArgs {
            provider: "gmail".to_string(),
            client_id: "client-1.apps.googleusercontent.com".to_string(),
            redirect_uri: Some("http://localhost:8765/cb".to_string()),
            scopes: vec![],
        };
        let output = run_oauth_init(args).expect("init");
        assert_eq!(output.provider, "gmail");
        assert!(output
            .authorization_url
            .starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(output.authorization_url.contains("response_type=code"));
        assert!(output.authorization_url.contains("code_challenge_method=S256"));
        assert!(output
            .authorization_url
            .contains(&format!("state={}", output.state)));
        // PKCE verifier and challenge are non-empty and distinct.
        assert!(!output.code_verifier.is_empty());
        assert!(!output.code_challenge.is_empty());
        assert_ne!(output.code_verifier, output.code_challenge);
    }

    /// Slice 41L: `connectors oauth init slack` uses Slack's
    /// authorize endpoint and Slack's default scopes.
    #[test]
    fn oauth_init_slack_uses_slack_endpoint() {
        let args = OauthInitArgs {
            provider: "slack".to_string(),
            client_id: "slack-app".to_string(),
            redirect_uri: None,
            scopes: vec![],
        };
        let output = run_oauth_init(args).expect("init");
        assert!(output
            .authorization_url
            .starts_with("https://slack.com/oauth/v2/authorize?"));
        // Slack default scopes
        assert!(output.authorization_url.contains("channels"));
    }

    /// Slice 41L adversarial: an unknown provider yields a clear
    /// diagnostic, not a silent default.
    #[test]
    fn oauth_init_unknown_provider_refused() {
        let args = OauthInitArgs {
            provider: "discord".to_string(),
            client_id: "x".to_string(),
            redirect_uri: None,
            scopes: vec![],
        };
        let err = run_oauth_init(args).unwrap_err();
        assert!(err.to_string().contains("unknown provider"));
    }

    /// A token endpoint that answers with a fixed new pair, or refuses
    /// the grant, without a network.
    struct StandIn {
        revoked: bool,
    }

    impl OAuth2RefreshHook for StandIn {
        fn refresh(&self, _refresh_token: &str) -> Result<OAuth2Tokens, corvid_connector_runtime::BearerTokenError> {
            if self.revoked {
                return Err(corvid_connector_runtime::BearerTokenError::Revoked("being refreshed".into()));
            }
            Ok(OAuth2Tokens {
                access_token: "NEW-ACCESS-7f3a".into(),
                refresh_token: "NEW-REFRESH-9c1e".into(),
                expires_at_ms: 1_900_000_000_000,
            })
        }
    }

    const OLD_SECRETS: [&str; 3] = ["OLD-ACCESS-11aa", "OLD-REFRESH-22bb", "CLIENT-SECRET-33cc"];
    const NEW_SECRETS: [&str; 2] = ["NEW-ACCESS-7f3a", "NEW-REFRESH-9c1e"];

    fn env(name: &str) -> Option<String> {
        match name {
            "GMAIL_ACCESS_TOKEN" => Some(OLD_SECRETS[0].into()),
            "GMAIL_REFRESH_TOKEN" => Some(OLD_SECRETS[1].into()),
            "GMAIL_CLIENT_SECRET" => Some(OLD_SECRETS[2].into()),
            "GMAIL_CLIENT_ID" => Some("client-1".into()),
            _ => None,
        }
    }

    fn rotate(args: OauthRotateArgs, revoked: bool) -> (Result<u8>, String, String) {
        let hook_for = move |_: &str, _: String, _: String| -> Result<Arc<dyn OAuth2RefreshHook>> {
            Ok(Arc::new(StandIn { revoked }))
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let result = run_oauth_rotate(args, &env, &hook_for, &mut out, &mut err);
        (result, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn says_no_secret(text: &str, secrets: &[&str]) {
        for secret in secrets {
            assert!(!text.contains(secret), "`{secret}` was shown: {text}");
        }
    }

    fn gmail(out: Option<std::path::PathBuf>) -> OauthRotateArgs {
        OauthRotateArgs { provider: "gmail".into(), token_id: "inbox".into(), out, ..Default::default() }
    }

    /// The pair and the secret are read from the environment; the new pair
    /// goes to a file only its owner can read; nothing a person reads holds
    /// a token or the secret, and nothing else is written.
    #[test]
    fn rotate_writes_the_new_pair_to_a_private_file_and_shows_no_secret() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("gmail-tokens.json");
        let (result, stdout, stderr) = rotate(gmail(Some(file.clone())), false);
        assert_eq!(result.unwrap(), 0);
        says_no_secret(&stdout, &[&OLD_SECRETS[..], &NEW_SECRETS[..]].concat());
        says_no_secret(&stderr, &[&OLD_SECRETS[..], &NEW_SECRETS[..]].concat());
        assert!(stdout.contains("only you can read"), "{stdout}");
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(written["access_token"], NEW_SECRETS[0]);
        assert_eq!(written["refresh_token"], NEW_SECRETS[1]);
        assert_eq!(written["token_id"], "inbox");
        assert!(!corvid_runtime::private_file::others_can_read(&file).unwrap());
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from("gmail-tokens.json")]);
    }

    /// Without the old flags, the new pair has no default place to go,
    /// and it is refused before the provider is asked, which may retire
    /// the old refresh token when it issues a new one.
    #[test]
    fn rotate_without_out_is_refused_before_the_refresh_and_shows_no_secret() {
        let never = |_: &str, _: String, _: String| -> Result<Arc<dyn OAuth2RefreshHook>> {
            panic!("the provider was asked though the new pair had nowhere to go")
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let result = run_oauth_rotate(gmail(None), &env, &never, &mut out, &mut err);
        let (stdout, stderr) = (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
        let error = result.unwrap_err().to_string();
        assert!(error.contains("--out <file>"), "{error}");
        for text in [&error, &stdout, &stderr] {
            says_no_secret(text, &[&OLD_SECRETS[..], &NEW_SECRETS[..]].concat());
        }
    }

    /// So is a file that cannot be written: in a directory that is not
    /// there, or with the name of one that is.
    #[test]
    fn a_file_that_cannot_be_written_is_refused_before_the_refresh() {
        let never = |_: &str, _: String, _: String| -> Result<Arc<dyn OAuth2RefreshHook>> {
            panic!("the provider was asked though the new pair could not be kept")
        };
        let dir = tempfile::tempdir().unwrap();
        for file in [dir.path().join("no-such-dir").join("tokens.json"), dir.path().to_path_buf()] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let error = run_oauth_rotate(gmail(Some(file)), &env, &never, &mut out, &mut err).unwrap_err().to_string();
            assert!(error.contains("Nothing was refreshed"), "{error}");
            says_no_secret(&error, &OLD_SECRETS);
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing is left behind");
    }

    /// The old flags still work, each with a warning that names the
    /// variable to set and never repeats the value it was given.
    #[test]
    fn the_old_flags_still_rotate_and_their_warnings_do_not_repeat_the_values() {
        let args = OauthRotateArgs {
            old_access_token: Some("FLAG-ACCESS-44dd".into()),
            old_refresh_token: Some("FLAG-REFRESH-55ee".into()),
            old_client_secret: Some("FLAG-SECRET-66ff".into()),
            client_id: Some("client-1".into()),
            ..gmail(None)
        };
        let (result, stdout, stderr) = rotate(args, false);
        assert_eq!(result.unwrap(), 0);
        says_no_secret(&stderr, &["FLAG-ACCESS-44dd", "FLAG-REFRESH-55ee", "FLAG-SECRET-66ff"]);
        says_no_secret(&stderr, &NEW_SECRETS);
        for name in ["GMAIL_ACCESS_TOKEN", "GMAIL_REFRESH_TOKEN", "GMAIL_CLIENT_SECRET", "--out <file>"] {
            assert!(stderr.contains(name), "no mention of {name}: {stderr}");
        }
        // Callers that read the printed pair keep working until the flags go.
        let printed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(printed["access_token"], NEW_SECRETS[0]);
        assert_eq!(printed["refresh_token"], NEW_SECRETS[1]);
        assert_eq!(printed["provider"], "gmail");
        says_no_secret(&stdout, &["FLAG-ACCESS-44dd", "FLAG-REFRESH-55ee", "FLAG-SECRET-66ff"]);
    }

    /// A refused grant writes nothing and its error holds no secret.
    #[test]
    fn a_refused_grant_writes_nothing_and_shows_no_secret() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("gmail-tokens.json");
        let (result, stdout, stderr) = rotate(gmail(Some(file.clone())), true);
        let error = result.unwrap_err().to_string();
        assert!(error.contains("revoked"), "{error}");
        for text in [&error, &stdout, &stderr] {
            says_no_secret(text, &OLD_SECRETS);
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing is left behind");
    }

    /// A missing variable is named, so the person knows what to set.
    #[test]
    fn a_missing_variable_is_named() {
        let hook_for = |_: &str, _: String, _: String| -> Result<Arc<dyn OAuth2RefreshHook>> {
            Ok(Arc::new(StandIn { revoked: false }))
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let error = run_oauth_rotate(gmail(None), &|_| None, &hook_for, &mut out, &mut err).unwrap_err();
        assert!(error.to_string().contains("`GMAIL_ACCESS_TOKEN`"), "{error}");
    }
}
