//! The address people reach a server at, which a sign-in provider sends
//! them back to.
//!
//! A provider returns a person to the `redirect_uri` the server gives it.
//! That address is never taken from a request: a request's `Host` and
//! `X-Forwarded-Host` are whatever the caller wrote. So a server whose
//! provider sign-in can run (its credentials are set, with or without
//! `--dev-sign-in`) refuses to start without `CORVID_PUBLIC_URL`, and both
//! servers check the value here, once, as they start. A server that signs
//! in only through `--dev-sign-in` needs no public address.

use super::dev::is_this_computer;

/// The setting that names the address people reach a server at.
pub const PUBLIC_URL_ENV: &str = "CORVID_PUBLIC_URL";

/// Why a server told to listen on `listen` and given `public_url` cannot
/// start, or `None` when it can. `provider_sign_in` says whether a
/// provider's sign-in can run there: its credentials are set, so
/// `/auth/<provider>/login` goes to the provider (`AuthContext::providers`
/// is not empty). Each reason is
/// one line that names the setting, so the built server can print it
/// beside the other settings it lacks.
pub fn refusal(provider_sign_in: bool, listen: &str, public_url: Option<&str>) -> Option<String> {
    let given = public_url.map(str::trim).filter(|url| !url.is_empty());
    let Some(url) = given else {
        return provider_sign_in.then(|| {
            format!(
                "`{PUBLIC_URL_ENV}` is not set: a sign-in provider sends people back to this server's address, and the server will not take that address from a request. Set it to the address people reach this server at, such as `{PUBLIC_URL_ENV}=https://app.example.com`, or to try it on this computer, `{PUBLIC_URL_ENV}={}`",
                local_address(listen)
            )
        });
    };
    let parsed = reqwest::Url::parse(url).ok();
    let host = parsed.as_ref().and_then(|parsed| parsed.host_str().map(str::to_string));
    let accepted = match (parsed.as_ref().map(reqwest::Url::scheme), host) {
        (Some("https"), Some(_)) => true,
        (Some("http"), Some(host)) => is_this_computer(&host),
        _ => false,
    };
    (!accepted).then(|| {
        format!(
            "`{PUBLIC_URL_ENV}={url}` is not an address this server can be reached at: write `https://` and the host people use, such as `{PUBLIC_URL_ENV}=https://app.example.com`. `http://` is accepted only for this computer, such as `{PUBLIC_URL_ENV}={}`, since a browser returns a `Secure` sign-in cookie only over HTTPS",
            local_address(listen)
        )
    })
}

/// The plain-HTTP address of this computer at `listen`'s port, the line a
/// developer pastes to try sign-in here.
fn local_address(listen: &str) -> String {
    let port = listen.rsplit_once(':').map(|(_, port)| port).filter(|port| port.parse::<u16>().is_ok_and(|port| port != 0));
    match port {
        Some(port) => format!("http://127.0.0.1:{port}"),
        None => "http://127.0.0.1:PORT".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server whose provider sign-in can run names the setting, says
    /// why, and gives the line to paste with its own port.
    #[test]
    fn a_live_provider_with_no_public_address_is_refused() {
        for given in [None, Some(""), Some("  ")] {
            let said = refusal(true, "127.0.0.1:4100", given).expect("refused");
            assert!(said.starts_with("`CORVID_PUBLIC_URL` is not set: a sign-in provider sends people back"), "{said}");
            assert!(said.contains("`CORVID_PUBLIC_URL=http://127.0.0.1:4100`"), "{said}");
        }
        let said = refusal(true, "127.0.0.1:0", None).unwrap();
        assert!(said.contains("`CORVID_PUBLIC_URL=http://127.0.0.1:PORT`"), "{said}");
    }

    /// Signing in only through the development page needs no address.
    #[test]
    fn no_live_provider_needs_no_public_address() {
        assert_eq!(refusal(false, "127.0.0.1:4100", None), None);
    }

    #[test]
    fn https_anywhere_and_http_on_this_computer_are_accepted() {
        for url in ["https://app.example.com", "https://app.example.com/", "https://127.0.0.1:8443", "http://127.0.0.1:4100", "http://localhost:4100", "http://[::1]:4100"] {
            assert_eq!(refusal(true, "127.0.0.1:4100", Some(url)), None, "{url}");
        }
    }

    /// Plain HTTP to another host, another scheme, or no host at all is
    /// refused by name, with what to write.
    #[test]
    fn any_other_address_is_refused_with_what_to_write() {
        for url in ["http://app.example.com", "app.example.com", "ftp://app.example.com", "https://", "http://10.0.0.5:8080"] {
            let said = refusal(true, "127.0.0.1:4100", Some(url)).expect(url);
            assert!(said.starts_with(&format!("`CORVID_PUBLIC_URL={url}` is not an address")), "{said}");
            assert!(said.contains("`CORVID_PUBLIC_URL=https://app.example.com`") && said.contains("`CORVID_PUBLIC_URL=http://127.0.0.1:4100`"), "{said}");
        }
        // A server with only the development page is refused a bad value too.
        assert!(refusal(false, "127.0.0.1:4100", Some("http://app.example.com")).is_some());
    }
}
