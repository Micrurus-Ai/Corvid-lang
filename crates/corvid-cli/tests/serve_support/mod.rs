//! What a test of a real `corvid serve` needs: a signed-in person and one
//! HTTP request. Shared so each serve test signs people in and reads replies
//! the same way.

#![allow(dead_code)]

use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

pub const CSRF_SECRET: &str = "corvid-test-csrf-secret-0123456789";

/// The bytes a client reads from a body sent with
/// `Transfer-Encoding: chunked`: the body without the sizes between its
/// chunks. A chunk may end anywhere, inside a word too, so text is searched
/// for only after this.
pub fn unchunked(mut raw: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    while let Some(end) = raw.windows(2).position(|pair| pair == b"\r\n") {
        let written = String::from_utf8_lossy(&raw[..end]).trim().to_string();
        let size = usize::from_str_radix(&written, 16).unwrap_or_else(|_| panic!("`{written}` is not a chunk's size"));
        if size == 0 {
            return body;
        }
        let start = end + 2;
        assert!(raw.len() >= start + size + 2, "the answer was cut off inside a chunk");
        body.extend_from_slice(&raw[start..start + size]);
        raw = &raw[start + size + 2..];
    }
    panic!("the answer was cut off before its last chunk")
}

/// What a route that answers `html` returned, read from the answer: a part
/// of a page is sent as a whole page with the part in its `main`
/// (docs/proposals/a-part-of-a-page-is-sent-as-a-page.md), so that part;
/// any other answer as it is, as text.
pub fn the_part(answer: &Value) -> String {
    let text = answer
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| answer.to_string());
    let finished = text.starts_with("<!doctype html><html")
        && text
            .contains("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    match (
        finished,
        text.find("<body><main>"),
        text.rfind("</main></body></html>"),
    ) {
        (true, Some(start), Some(end)) if start + "<body><main>".len() <= end => {
            // Without the page's live region, which every page with
            // Corvid's look is given first in its `main`.
            let part = &text[start + "<body><main>".len()..end];
            part.strip_prefix(corvid_runtime::page_look::NOTICE_REGION)
                .unwrap_or(part)
                .to_string()
        }
        _ => text,
    }
}

/// Sign `actor` in, with `role`, in the served app's auth store under
/// `data`; the headers a request from them carries.
pub fn seed_actor(data: &Path, actor: &str, role: &str) -> Vec<(String, String)> {
    seed_actor_with(data, actor, Some(role))
}

/// [`seed_actor`], with no role when `role` is `None`.
pub fn seed_actor_with(data: &Path, actor: &str, role: Option<&str>) -> Vec<(String, String)> {
    seed_session(data, actor, "public", role, 9_000_000_000_000)
}

/// Sign `actor` in, in `tenant`, with a session that expires at
/// `expires_ms`; the headers a request from them carries.
pub fn seed_session(
    data: &Path,
    actor: &str,
    tenant: &str,
    role: Option<&str>,
    expires_ms: u64,
) -> Vec<(String, String)> {
    seed_session_checked_with(
        data,
        actor,
        tenant,
        role,
        expires_ms,
        CSRF_SECRET.as_bytes(),
    )
}

/// [`seed_session`], its CSRF token minted with `csrf_secret`: for a server
/// whose secret is the one it keeps in its data directory.
pub fn seed_session_checked_with(
    data: &Path,
    actor: &str,
    tenant: &str,
    role: Option<&str>,
    expires_ms: u64,
    csrf_secret: &[u8],
) -> Vec<(String, String)> {
    use corvid_runtime::{mint_csrf_token, AuthActor, SessionAuthRuntime, SessionCreate};
    let auth = SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    auth.upsert_actor(AuthActor {
        id: actor.into(),
        tenant_id: tenant.into(),
        display_name: actor.into(),
        actor_kind: "user".into(),
        auth_method: "oauth".into(),
        assurance_level: "aal1".into(),
        role_fingerprint: String::new(),
        permission_fingerprint: String::new(),
        created_ms: 0,
        updated_ms: 0,
    })
    .unwrap();
    if let Some(role) = role {
        auth.grant_actor_role(actor, role, 1).unwrap();
    }
    let token = format!("token-{actor}");
    let binding = format!("csrf-{actor}");
    auth.create_session(SessionCreate {
        id: format!("session-{actor}"),
        actor_id: actor.into(),
        tenant_id: tenant.into(),
        raw_token: token.clone(),
        issued_ms: 1,
        expires_ms,
        csrf_binding_id: binding.clone(),
    })
    .unwrap();
    let csrf = mint_csrf_token(&binding, csrf_secret).unwrap();
    vec![
        (
            "Cookie".to_string(),
            format!("corvid_session={token}; corvid_csrf={csrf}"),
        ),
        ("X-CSRF-Token".to_string(), csrf),
    ]
}

/// End every session `actor` has, as a sign-out or a role change does.
pub fn revoke_sessions(data: &Path, actor: &str) {
    let auth = corvid_runtime::SessionAuthRuntime::open(data.join("auth.sqlite")).unwrap();
    auth.revoke_actor_sessions(actor, 2).unwrap();
}

/// One request; its status, its headers (lowercased names) and its body as
/// JSON, or as a string when it is not JSON.
pub fn request(
    port: u16,
    method: &str,
    path: &str,
    body: &str,
    headers: &[(String, String)],
) -> Option<(u16, Vec<(String, String)>, Value)> {
    request_as(port, method, path, "application/json", body, headers)
}

/// [`request`], with the body sent as `content_type`.
pub fn request_as(
    port: u16,
    method: &str,
    path: &str,
    content_type: &str,
    body: &str,
    headers: &[(String, String)],
) -> Option<(u16, Vec<(String, String)>, Value)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .ok()?;
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    write!(stream, "{head}\r\n{body}").ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let (top, rest) = raw.split_once("\r\n\r\n")?;
    let mut lines = top.lines();
    let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let names = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    Some((
        status,
        names,
        serde_json::from_str(rest).unwrap_or(Value::String(rest.to_string())),
    ))
}

/// An answer's headers (lowercased names) as the two servers are held to
/// them (docs/proposals/the-two-servers-send-the-same-headers.md), in
/// order of name. Only what is meant to differ is left out or written
/// over, and each is named here:
/// - `date` is the moment of the answer, and `connection` echoes the
///   test's own request;
/// - `x-corvid-request-id` is a value each server makes, so it is kept as
///   whether it has the one form (`corvid_runtime::request_id`);
/// - a cookie is kept as its name, an approval or a run as `<id>`, and
///   `corvid-run` as whether it is there: each server makes its own.
///
/// `content-length` is compared: the two servers compress the same
/// answers, so the same answer has the same length on both.
pub fn compared_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    let made_here = |value: &str, before: &str| value.strip_prefix(before).map(|rest| {
        let after = rest.find('/').map_or("", |at| &rest[at..]);
        format!("{before}<id>{after}")
    });
    let mut kept: Vec<(String, String)> = headers
        .iter()
        .filter(|(name, _)| name != "date" && name != "connection")
        .map(|(name, value)| {
            let value = match name.as_str() {
                "x-corvid-request-id" if corvid_runtime::request_id::well_formed(value) => "(an id)".to_string(),
                "set-cookie" => value.split('=').next().unwrap_or("").to_string(),
                "corvid-run" if !value.is_empty() => "(a run)".to_string(),
                "location" => made_here(value, "/__approvals/").or_else(|| made_here(value, "/runs/")).unwrap_or_else(|| value.clone()),
                _ => value.clone(),
            };
            (name.clone(), value)
        })
        .collect();
    kept.sort();
    kept
}

/// Hold a built server's answer and `corvid serve`'s answer to the same
/// headers ([`compared_headers`]); `what` names the request in the failure.
#[track_caller]
pub fn same_headers(what: &str, built: &[(String, String)], serve: &[(String, String)]) {
    assert_eq!(compared_headers(serve), compared_headers(built), "{what}: corvid serve's headers (left) and the built server's (right) differ");
}

/// The same headers with one more.
pub fn with(headers: &[(String, String)], extra: (&str, &str)) -> Vec<(String, String)> {
    let mut all = headers.to_vec();
    all.push((extra.0.to_string(), extra.1.to_string()));
    all
}

/// A live `GET /runs/<run>/progress`, read one event at a time.
pub struct Progress {
    lines: std::io::BufReader<TcpStream>,
}

impl Progress {
    pub fn open(port: u16, path: &str, headers: &[(String, String)]) -> (u16, Self) {
        use std::io::BufRead;
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let mut head =
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept: text/event-stream\r\n");
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        write!(stream, "{head}\r\n").unwrap();
        let mut lines = std::io::BufReader::new(stream);
        let mut status_line = String::new();
        lines.read_line(&mut status_line).unwrap();
        let status = status_line
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        loop {
            let mut line = String::new();
            lines.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
        }
        (status, Self { lines })
    }

    /// The next `progress` event's ID and data, or `None` once the stream
    /// ends. Chunked framing lines are skipped.
    pub fn next(&mut self) -> Option<(u64, Value)> {
        use std::io::BufRead;
        let (mut id, mut data) = (None, None);
        loop {
            let mut line = String::new();
            if self.lines.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let line = line.trim_end();
            if let Some(value) = line.strip_prefix("id:") {
                id = value.trim().parse().ok();
            } else if let Some(value) = line.strip_prefix("data:") {
                data = serde_json::from_str(value.trim()).ok();
            } else if line.is_empty() {
                if let (Some(id), Some(data)) = (id, data.take()) {
                    return Some((id, data));
                }
            } else if line == "0" {
                return None;
            }
        }
    }

    /// Events until one satisfies `until`, which is answered.
    pub fn until(&mut self, until: impl Fn(&Value) -> bool) -> Value {
        loop {
            let (_, data) = self
                .next()
                .expect("the stream reaches the expected snapshot");
            if until(&data) {
                return data;
            }
        }
    }
}

/// Start `command`, a `corvid serve` told `--listen 127.0.0.1:0`, and return
/// it with the port the operating system gave it, read from the line serve
/// prints once it listens. Choosing a free port first and handing it to the
/// server leaves a gap in which another test, run in parallel, can take the
/// same port, and then requests reach the other test's server; a port the
/// server bound itself has no such gap.
pub fn serve_on_its_own_port(command: &mut std::process::Command) -> (std::process::Child, u16) {
    let (child, port, _) = serve_on_its_own_port_saying(command);
    (child, port)
}

/// What a server has printed on its standard output so far, kept as it is
/// printed.
#[derive(Clone, Default)]
pub struct Said(std::sync::Arc<std::sync::Mutex<String>>);

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.lock().unwrap())
    }
}

impl Said {
    /// Whether the server has printed `text`.
    pub fn contains(&self, text: &str) -> bool {
        self.0.lock().unwrap().contains(text)
    }
}

/// [`serve_on_its_own_port`], keeping every line the server prints, before
/// and after it listens.
pub fn serve_on_its_own_port_saying(command: &mut std::process::Command) -> (std::process::Child, u16, Said) {
    use std::io::BufRead;
    let said = Said::default();
    let keep = |line: &str| {
        let mut text = said.0.lock().unwrap();
        text.push_str(line);
        text.push('\n');
    };
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("start corvid serve");
    let stdout = child.stdout.take().expect("serve's output");
    let mut lines = std::io::BufReader::new(stdout).lines();
    let port = loop {
        match lines.next() {
            Some(Ok(line)) => {
                keep(&line);
                if let Some(address) = line
                    .strip_prefix("corvid serve: listening on http://")
                    .or_else(|| line.strip_prefix("listening: http://"))
                {
                    break address
                        .rsplit(':')
                        .next()
                        .and_then(|port| port.trim().parse().ok())
                        .expect("a port in serve's address");
                }
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                // A test that pipes serve's stderr hears why it stopped.
                let mut stderr = String::new();
                if let Some(mut pipe) = child.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut pipe, &mut stderr);
                }
                panic!(
                    "corvid serve stopped before it listened: {}",
                    stderr.trim_end()
                );
            }
        }
    };
    // Keep reading what serve prints, so a full pipe never blocks it.
    let kept = said.clone();
    std::thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            let mut text = kept.0.lock().unwrap();
            text.push_str(&line);
            text.push('\n');
        }
    });
    (child, port, said)
}

/// The folder this suite's server builds compile in, so the Rust libraries
/// a server needs compile once for the run and not once per test (about a
/// minute each): the one `CORVID_SERVER_BUILD_CACHE` names, as CI sets it
/// for every test, or else `generated-servers` inside Cargo's build
/// directory. It is a build directory of its own, never the workspace's:
/// a server build there would compile into the folder the tests' own
/// binaries and the runtime archive are read from.
pub fn shared_server_build_folder() -> std::path::PathBuf {
    std::env::var_os("CORVID_SERVER_BUILD_CACHE")
        .filter(|named| !named.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| corvid_test_paths::cargo_target_dir().join("generated-servers"))
}

/// Build `main.cor` in `dir` with `corvid build --target=server` and return
/// the command that starts the built server on a port it picks itself;
/// start it with [`serve_on_its_own_port`], which reads either server's
/// listening line.
pub fn built_server(dir: &Path) -> std::process::Command {
    built_server_of(dir, "main.cor")
}

/// [`built_server`] for a program whose entry is `entry`, relative to `dir`,
/// such as a web project's `src/main.cor`.
pub fn built_server_of(dir: &Path, entry: &str) -> std::process::Command {
    // Built for tests, since the tests that start it set test switches.
    let out = corvid_test_paths::corvid_build_for_tests(env!("CARGO_BIN_EXE_corvid"))
        .args([entry, "--target=server"])
        .current_dir(dir)
        .env("CORVID_SERVER_BUILD_CACHE", shared_server_build_folder())
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid build");
    assert!(
        out.status.success(),
        "build: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stem = Path::new(entry).file_stem().and_then(|stem| stem.to_str()).expect("an entry file");
    let binary = format!("{stem}_server{}", if cfg!(windows) { ".exe" } else { "" });
    let mut command = std::process::Command::new(dir.join("target").join("server").join(binary));
    command.env("CORVID_PORT", "0").current_dir(dir);
    command
}

/// A `POST` that waits as long as the server takes, so the server, not
/// the caller, decides how the call ends: its status and body, or `None`
/// when the connection closed with no answer.
pub fn patient_post(port: u16, path: &str, headers: &[(String, String)]) -> Option<(u16, Value)> {
    let mut stream = open_post(port, path, headers)?;
    stream.set_read_timeout(Some(Duration::from_secs(120))).ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let (top, body) = raw.split_once("\r\n\r\n")?;
    let status = top.split_whitespace().nth(1)?.parse().ok()?;
    Some((status, serde_json::from_str(body).unwrap_or(Value::String(body.to_string()))))
}

/// Send a `POST` with the body `{}` and return its connection with the
/// answer unread, for a caller that goes on to wait, or to leave.
pub fn open_post(port: u16, path: &str, headers: &[(String, String)]) -> Option<TcpStream> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let mut head = format!("POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    write!(stream, "{head}\r\n{{}}").ok()?;
    Some(stream)
}

/// How long before the end of a UTC day `with_the_day_ahead` waits it out.
const DAY_AHEAD_SECS: u64 = 120;

/// Wait for the next UTC day when this one is about to end. For a test of
/// a server's record of one day: run across midnight it has two, one for
/// each day, as it should.
pub fn with_the_day_ahead() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    if let Some(left) = left_of_a_short_day(now) {
        std::thread::sleep(std::time::Duration::from_secs(left + 1));
    }
}

/// The seconds left of the UTC day at `now`, when they are too few.
pub fn left_of_a_short_day(now: u64) -> Option<u64> {
    let left = 86_400 - now % 86_400;
    (left <= DAY_AHEAD_SECS).then_some(left)
}
