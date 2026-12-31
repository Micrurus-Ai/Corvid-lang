//! `corvid act --server <url> --token-file <file>` (assistant authority
//! B11-5): call an action on a running server with a grant the person made,
//! so an operator acts as themselves with no more authority than the grant
//! gives them. The server checks the grant, the action's `requires` and the
//! input again, exactly as for an assistant's call through the grant.
//!
//! The grant's token is a credential, so it is never sent over plain HTTP
//! to another machine, and a token file other users could read is refused.

use std::path::Path;

use anyhow::Result;

/// Where to call the action, and the grant to call it with.
pub(crate) struct Remote<'a> {
    pub(crate) server: &'a str,
    pub(crate) token_file: &'a Path,
}

/// POST `body` to the action's `path` on the server, print the answer, and
/// say whether it succeeded. A `durable` action is started as a run and
/// followed until it ends. When the server answers retried calls once
/// (`retries`, the header its contract names), the call carries one key
/// for this command and is sent again with it after a dropped connection
/// or while the first attempt still runs, so it never runs twice; without
/// it, nothing is sent again.
pub(crate) fn call(remote: &Remote<'_>, path: &str, body: &serde_json::Value, durable: bool, retries: Option<&str>) -> Result<u8> {
    let url = match action_url(remote.server, path) {
        Ok(url) => url,
        Err(reason) => {
            eprintln!("error: {reason}");
            return Ok(1);
        }
    };
    let token = match read_token(remote.token_file) {
        Ok(token) => token,
        Err(reason) => {
            eprintln!("error: {reason}");
            return Ok(1);
        }
    };
    let client = reqwest::blocking::Client::builder().redirect(reqwest::redirect::Policy::none()).build()?;
    let bearer = token.expose_text().unwrap_or_default();
    let key = retries.map(|header| (header, new_key()));
    let attempts = if key.is_some() { 3 } else { 1 };
    let mut attempt = 0;
    let answer = loop {
        attempt += 1;
        let mut post = client.post(&url).bearer_auth(bearer).json(body);
        if durable {
            post = post.header("Prefer", "respond-async");
        }
        if let Some((header, key)) = &key {
            post = post.header(*header, key.as_str());
        }
        match post.send().map_err(|error| corvid_runtime::library_error::message(&error)) {
            // The first attempt with this key still runs: wait, then ask
            // again for its answer.
            Ok(answer) if answer.status() == reqwest::StatusCode::CONFLICT && attempt < attempts => {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            Ok(answer) => break answer,
            Err(error) if attempt < attempts => {
                eprintln!("the connection to `{}` dropped ({error}); sending the same call again, which the server answers once", corvid_text::library_error::addresses_without_credentials(&url));
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            Err(error) => {
                eprintln!("error: cannot reach `{}`: {error}", corvid_text::library_error::addresses_without_credentials(&url));
                return Ok(1);
            }
        }
    };
    let status = answer.status();
    let text = answer.text().unwrap_or_default();
    let json: Option<serde_json::Value> = serde_json::from_str(&text).ok();
    if durable && status == reqwest::StatusCode::ACCEPTED {
        let Some(run) = json.as_ref().and_then(|v| v["run"].as_str()) else {
            eprintln!("error: the server accepted the run but named none: {text}");
            return Ok(1);
        };
        let base = remote.server.trim_end_matches('/');
        return crate::act_run::follow(&client, base, bearer, run);
    }
    if status.is_success() {
        match &json {
            Some(value) => println!("{}", serde_json::to_string_pretty(value)?),
            None => println!("{text}"),
        }
        return Ok(0);
    }
    eprintln!("error: the server answered {}", refusal(status.as_u16(), json.as_ref()));
    Ok(1)
}

/// `403 \`confirmation_required\`: ...`, from an answer's status and body.
pub(crate) fn refusal(status: u16, body: Option<&serde_json::Value>) -> String {
    let error = body.and_then(|v| v["error"].as_str()).unwrap_or("refused");
    let detail = body.and_then(|v| v["detail"].as_str().or(v["message"].as_str())).unwrap_or("");
    format!("{status} `{error}`{}", if detail.is_empty() { String::new() } else { format!(": {detail}") })
}

/// A new key naming this command's call: 128 random bits as hex.
fn new_key() -> String {
    let mut bytes = [0u8; 16];
    corvid_crypto::fill_random(&mut bytes).expect("the operating system's random source");
    corvid_hex::encode(&bytes)
}

/// The action's address on `server`. A token is sent over `https`, or over
/// `http` only to this machine, where nothing on the network can read it.
fn action_url(server: &str, path: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(server).map_err(|e| format!("`--server {server}` is not a URL: {e}"))?;
    let local = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "::1"));
    match parsed.scheme() {
        "https" => {}
        "http" if local => {}
        "http" => {
            return Err(format!(
                "`--server {server}` is plain HTTP to another machine, which would send the grant's token readable on the network; use `https://`"
            ))
        }
        other => return Err(format!("`--server {server}` uses `{other}`; give an `https://` address")),
    }
    Ok(format!("{}{path}", server.trim_end_matches('/')))
}

/// The grant's token from `file`, which must be readable by its owner alone.
fn read_token(file: &Path) -> Result<corvid_crypto::Secret, String> {
    let show = file.display();
    let open = corvid_runtime::private_file::others_can_read(file).map_err(|e| format!("cannot read the token file `{show}`: {e}"))?;
    if open {
        let fix = if cfg!(windows) {
            format!("remove every other user and group from its access list (`icacls {show} /inheritance:r /grant:r %USERNAME%:F`)")
        } else {
            format!("run `chmod 600 {show}`")
        };
        return Err(format!("the token file `{show}` can be read by other users, so the grant in it is not yours alone; {fix} and call again"));
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("cannot read the token file `{show}`: {e}"))?;
    let token = text.trim();
    if token.is_empty() {
        return Err(format!("the token file `{show}` is empty; it holds the `token` a grant was made with"));
    }
    Ok(corvid_crypto::Secret::new(token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_goes_over_https_or_to_this_machine_only() {
        assert_eq!(action_url("https://app.example/", "/actions/move_card").unwrap(), "https://app.example/actions/move_card");
        assert_eq!(action_url("http://127.0.0.1:8080", "/actions/move_card").unwrap(), "http://127.0.0.1:8080/actions/move_card");
        assert!(action_url("http://localhost:8080", "/actions/x").is_ok());
        let refused = action_url("http://app.example", "/actions/x").unwrap_err();
        assert!(refused.contains("plain HTTP") && refused.contains("https://"), "{refused}");
        assert!(action_url("ftp://app.example", "/actions/x").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_token_file_others_can_read_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("grant.txt");
        std::fs::write(&file, "corvid_grant_abc\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let refused = read_token(&file).unwrap_err();
        assert!(refused.contains("chmod 600") && !refused.contains("corvid_grant_abc"), "{refused}");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read_token(&file).unwrap().expose_text(), Some("corvid_grant_abc"));
    }
}
