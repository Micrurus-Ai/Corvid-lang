//! A sign-in provider sends a person back to the address the server gives
//! it. Both servers once built that address from the request's `Host`
//! when no public address was set, a header the caller writes, and started
//! without one. Now a server whose provider sign-in can run refuses to
//! start without a sound `CORVID_PUBLIC_URL`, and the address a provider
//! is given never depends on the request
//! (`corvid_runtime::sign_in::public_address`, readiness 438).

mod serve_support;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};

const BOARD: &str = r#"identity workspace:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("project")
    roles:
        editor: "board.edit"

action rename(card: Int, title: String) -> String requires permission("board.edit"):
    return title + " #" + card.to_string()
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A port nothing listens on, so a refusal can name the real one.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// [`BOARD`] with Google's credentials set, `built` or under `corvid serve`,
/// listening on `port` on this computer, with `public_url` when given.
fn board(dir: &Path, built: bool, port: u16, public_url: Option<&str>) -> Command {
    std::fs::write(dir.join("main.cor"), BOARD).unwrap();
    std::fs::create_dir_all(dir.join("state")).unwrap();
    let mut command = if built {
        let mut command = serve_support::built_server(dir);
        command.env("CORVID_PORT", port.to_string());
        command
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", &format!("127.0.0.1:{port}")]).current_dir(dir);
        command
    };
    command
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .env_remove(corvid_runtime::sign_in::plain_http_here::SERVER_LISTEN_ENV)
        .env_remove(corvid_runtime::sign_in::dev::DEV_SIGN_IN_ENV);
    match public_url {
        Some(url) => command.env("CORVID_PUBLIC_URL", url),
        None => command.env_remove("CORVID_PUBLIC_URL"),
    };
    command
}

/// What a server that refuses to start says, and its exit status. A server
/// still running after 60 seconds started when it should have refused, and
/// fails the test rather than hang it.
fn refused(mut command: Command) -> (String, Option<i32>) {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().expect("the server runs");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the server started when it should have refused to");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let mut said = String::new();
    child.stderr.take().unwrap().read_to_string(&mut said).unwrap();
    (said, status.code())
}

/// `GET path` with each of `headers` as written, `Host` among them: the
/// status and the headers of the answer.
fn get(port: u16, path: &str, headers: &[(&str, &str)]) -> (u16, Vec<(String, String)>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut head = format!("GET {path} HTTP/1.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let mut lines = answer.split("\r\n");
    let status = lines.next().and_then(|line| line.split(' ').nth(1)).and_then(|code| code.parse().ok()).unwrap_or(0);
    let headers = lines
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    (status, headers)
}

/// The `redirect_uri` a server gives Google when a sign-in starts with
/// these request headers, and the cookie that keeps the page to return to.
fn sign_in_starts(port: u16, headers: &[(&str, &str)]) -> (String, String) {
    let (status, answer) = get(port, "/auth/google/login?next=/cards/7", headers);
    assert_eq!(status, 302, "{answer:?}");
    let location = answer.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone()).expect("a redirect");
    let url = reqwest::Url::parse(&location).unwrap();
    let redirect_uri = url.query_pairs().find(|(name, _)| name == "redirect_uri").map(|(_, value)| value.to_string()).expect("a redirect_uri");
    let kept = answer.iter().find(|(name, value)| name == "set-cookie" && value.starts_with("corvid_return_to=")).map(|(_, value)| value.clone()).expect("the page to return to is kept");
    (redirect_uri, kept)
}

/// Each server started with `public_url`: what it said as it started, and
/// how a sign-in starts on it with an honest request and with a forged one.
fn started(built: bool, public_url: &str) -> (serve_support::Said, (String, String), (String, String)) {
    let dir = tempfile::tempdir().unwrap();
    let mut command = board(dir.path(), built, 0, Some(public_url));
    let (child, port, said) = serve_support::serve_on_its_own_port_saying(command.stdout(Stdio::piped()));
    let _server = Guard(child);
    let honest = sign_in_starts(port, &[("Host", &format!("127.0.0.1:{port}"))]);
    let forged = sign_in_starts(port, &[("Host", "evil.example"), ("X-Forwarded-Host", "evil.example"), ("X-Forwarded-Proto", "https")]);
    (said, honest, forged)
}

/// With credentials set and no public address, both servers refuse alike,
/// name the setting, say why, and give the line to paste with the port
/// they were told to listen on.
#[test]
fn a_provider_with_no_public_address_is_refused_alike() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let (served, served_code) = refused(board(dir.path(), false, port, None));
    let (built, built_code) = refused(board(dir.path(), true, port, None));
    for said in [&served, &built] {
        assert!(said.contains("`CORVID_PUBLIC_URL` is not set: a sign-in provider sends people back to this server's address, and the server will not take that address from a request"), "{said}");
        assert!(said.contains(&format!("`CORVID_PUBLIC_URL=http://127.0.0.1:{port}`")), "{said}");
    }
    assert_eq!((served_code, built_code), (Some(1), Some(1)), "{served}\n{built}");
}

/// Plain HTTP to another host would put a sign-in cookie that must be
/// `Secure` on a connection that cannot carry it: refused alike, with what
/// to write.
#[test]
fn plain_http_to_another_host_is_refused_alike() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let url = "http://app.example.com";
    let (served, served_code) = refused(board(dir.path(), false, port, Some(url)));
    let (built, built_code) = refused(board(dir.path(), true, port, Some(url)));
    for said in [&served, &built] {
        assert!(said.contains("`CORVID_PUBLIC_URL=http://app.example.com` is not an address this server can be reached at"), "{said}");
        assert!(said.contains("`CORVID_PUBLIC_URL=https://app.example.com`"), "{said}");
    }
    assert_eq!((served_code, built_code), (Some(1), Some(1)), "{served}\n{built}");
}

/// Behind https, both servers give the provider the public address whatever
/// the request's `Host` or `X-Forwarded-Host` says, mark the cookie
/// `Secure`, and print no plain-HTTP note.
#[test]
fn behind_https_the_provider_is_given_the_public_address_whatever_the_request_says() {
    let url = "https://app.example.com";
    let note = corvid_runtime::sign_in::plain_http_here::NOTE;
    let (served_said, served_honest, served_forged) = started(false, url);
    let (built_said, built_honest, built_forged) = started(true, url);
    for (said, honest, forged) in [(&served_said, &served_honest, &served_forged), (&built_said, &built_honest, &built_forged)] {
        assert!(!said.contains(note), "{said}");
        assert_eq!(honest.0, "https://app.example.com/auth/google/callback");
        assert_eq!(forged.0, honest.0, "a forged Host changed the address the provider is given");
        assert!(honest.1.contains("Secure"), "{}", honest.1);
    }
}

/// A public address on this computer over plain HTTP is a choice the
/// operator wrote down: both servers leave the cookie unmarked there and
/// say so as they start, and still give the provider that address and no
/// other.
#[test]
fn a_plain_http_address_on_this_computer_leaves_the_cookie_unmarked_and_says_so() {
    let url = "http://127.0.0.1:4100";
    let note = corvid_runtime::sign_in::plain_http_here::NOTE;
    let (served_said, served_honest, served_forged) = started(false, url);
    let (built_said, built_honest, built_forged) = started(true, url);
    assert!(served_said.contains(&format!("corvid serve: {note}")), "{served_said}");
    assert!(built_said.contains(&format!("corvid server: {note}")), "{built_said}");
    for (honest, forged) in [(&served_honest, &served_forged), (&built_honest, &built_forged)] {
        assert_eq!(honest.0, "http://127.0.0.1:4100/auth/google/callback");
        assert_eq!(forged.0, honest.0, "a forged Host changed the address the provider is given");
        assert!(!honest.1.contains("Secure"), "{}", honest.1);
    }
}

/// Every starter declares `provider google` and runs with `--dev-sign-in`
/// and no credentials: no provider sign-in can run, so both servers start
/// with no public address, as before.
#[test]
fn development_sign_in_alone_needs_no_public_address() {
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut command = board(dir.path(), built, 0, None);
        command.arg("--dev-sign-in").env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID").env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET");
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        let _server = Guard(child);
        assert_eq!(serve_support::request(port, "GET", "/auth/dev", "", &[]).expect("the page answers").0, 200, "built: {built}");
    }
}
