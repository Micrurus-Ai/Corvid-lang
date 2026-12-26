//! The wire between a built server's route runners and the one runner
//! that holds Python for the whole server (`docs/proposals/a-built-server-keeps-python-warm.md`).
//!
//! A route runner sends the plugin's own request text to the host and
//! gets the plugin's reply text back, unchanged: what crosses is exactly
//! what `python_plugin::request_text` would hand the plugin in-process.
//! The host answers each request through that same `request_text`, so it
//! reaches Python only on the one thread that loads Python.
//!
//! Each connection carries one call: the token, then the request, each a
//! frame (a four-byte big-endian length, then that many bytes), and then
//! the reply as one frame. The host listens on 127.0.0.1 only, compares
//! the token in constant time, refuses a frame over [`MAX_FRAME`], and
//! never logs a request or a reply, since either can hold a secret.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// Set to `serve` on the runner a built server keeps to hold Python.
pub const HOST_ENV: &str = "CORVID_PYTHON_HOST";
/// Where the host listens, given to every route runner: `127.0.0.1:<port>`.
pub const ADDRESS_ENV: &str = "CORVID_PYTHON_HOST_ADDRESS";
/// The token the server's first host made, which the server gives every
/// route runner, and a restarted host. A connection that does not open
/// with it gets no answer.
pub const TOKEN_ENV: &str = "CORVID_PYTHON_HOST_TOKEN";
/// The port a restarted host listens on again, so route runners already
/// running still reach it. A first host picks its own.
pub const PORT_ENV: &str = "CORVID_PYTHON_HOST_PORT";

/// The largest request or reply one frame carries: 256 MiB. A Python call
/// that sends or returns more is refused by name, never cut short.
pub const MAX_FRAME: usize = 256 * 1024 * 1024;

/// How long a route runner keeps trying to reach a host that is starting
/// again, before the call is an outage.
const REACH_FOR: Duration = Duration::from_secs(5);

/// Why a call through the host has no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum HostFailure {
    /// The call never reached a host: no host listened, or it closed the
    /// connection before reading the request. Nothing of it ran.
    NotReached(String),
    /// The call reached the host and no answer came back. It may have
    /// run, so it is never sent again.
    Unanswered(String),
    /// A request or reply over [`MAX_FRAME`].
    TooLarge(usize),
}

impl std::fmt::Display for HostFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotReached(why) => write!(f, "the Python host could not be reached ({why})"),
            Self::Unanswered(why) => write!(f, "the Python host stopped while answering this call ({why})"),
            Self::TooLarge(len) => write!(f, "a Python call of {len} bytes is over the {MAX_FRAME}-byte limit for one call"),
        }
    }
}

/// The host this route runner was given, if any. The host itself never
/// has one: it answers through its own plugin.
pub fn assigned() -> Option<(String, String)> {
    if std::env::var(HOST_ENV).as_deref() == Ok("serve") {
        return None;
    }
    let address = std::env::var(ADDRESS_ENV).ok().filter(|a| !a.is_empty())?;
    let token = std::env::var(TOKEN_ENV).ok().filter(|t| !t.is_empty())?;
    Some((address, token))
}

/// Sends `request` to the host at `address` and returns its reply.
/// A call that never reached a host is tried again while one starts
/// again, for up to [`REACH_FOR`]; a call that reached one never is.
pub fn call(address: &str, token: &str, request: &str) -> Result<String, HostFailure> {
    if request.len() > MAX_FRAME {
        return Err(HostFailure::TooLarge(request.len()));
    }
    let started = Instant::now();
    loop {
        match call_once(address, token, request) {
            Err(HostFailure::NotReached(_)) if started.elapsed() < REACH_FOR => {
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

fn call_once(address: &str, token: &str, request: &str) -> Result<String, HostFailure> {
    let mut stream = TcpStream::connect(address).map_err(|e| HostFailure::NotReached(e.to_string()))?;
    let _ = stream.set_nodelay(true);
    // Until the request is written whole, nothing of the call has run.
    write_frame(&mut stream, token.as_bytes()).map_err(|e| HostFailure::NotReached(e.to_string()))?;
    write_frame(&mut stream, request.as_bytes()).map_err(|e| HostFailure::NotReached(e.to_string()))?;
    match read_frame(&mut stream) {
        Ok(reply) => String::from_utf8(reply).map_err(|e| HostFailure::Unanswered(e.to_string())),
        Err(FrameError::TooLarge(len)) => Err(HostFailure::TooLarge(len)),
        Err(FrameError::Io(e)) => Err(HostFailure::Unanswered(e.to_string())),
    }
}

/// Listens on 127.0.0.1 at `port` (0 picks one) for the host.
pub fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
}

/// Answers every connection on `listener` that opens with `token`, one
/// call each, with `answer`. Each connection has its own thread; `answer`
/// is what makes calls take turns. A reply nobody waits for any more is
/// dropped. Returns only when the listener fails.
pub fn serve(listener: TcpListener, token: String, answer: fn(&str) -> String) {
    let token = std::sync::Arc::new(token);
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let token = token.clone();
        std::thread::spawn(move || answer_connection(stream, &token, answer));
    }
}

fn answer_connection(mut stream: TcpStream, token: &str, answer: fn(&str) -> String) {
    let _ = stream.set_nodelay(true);
    let Ok(offered) = read_frame(&mut stream) else { return };
    if !same_token(&offered, token.as_bytes()) {
        return;
    }
    let request = match read_frame(&mut stream) {
        Ok(request) => request,
        Err(FrameError::TooLarge(len)) => {
            let _ = write_frame(&mut stream, refusal(&HostFailure::TooLarge(len)).as_bytes());
            return;
        }
        Err(FrameError::Io(_)) => return,
    };
    let Ok(request) = String::from_utf8(request) else { return };
    let reply = answer(&request);
    let reply = if reply.len() > MAX_FRAME { refusal(&HostFailure::TooLarge(reply.len())) } else { reply };
    let _ = write_frame(&mut stream, reply.as_bytes());
}

/// A reply in the plugin's own shape for a call the host refuses, so the
/// route runner reads it as it reads any plugin reply.
fn refusal(failure: &HostFailure) -> String {
    serde_json::json!({ "error": { "module": "", "function": "", "traceback": failure.to_string() } }).to_string()
}

fn same_token(offered: &[u8], token: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    offered.len() == token.len() && bool::from(offered.ct_eq(token))
}

/// A fresh token for one server's start: 32 random bytes, as hex.
pub fn new_token() -> String {
    use rand_core::RngCore;
    let mut bytes = [0u8; 32];
    rand_core::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

enum FrameError {
    TooLarge(usize),
    Io(std::io::Error),
}

fn write_frame(stream: &mut impl Write, bytes: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(bytes.len()).map_err(|_| std::io::Error::other("frame too long"))?;
    stream.write_all(&len.to_be_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}

fn read_frame(stream: &mut impl Read) -> Result<Vec<u8>, FrameError> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).map_err(FrameError::Io)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(FrameError::TooLarge(len));
    }
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes).map_err(FrameError::Io)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo(request: &str) -> String {
        format!("answered {request}")
    }

    fn host() -> (String, String) {
        let listener = listen(0).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let token = new_token();
        let kept = token.clone();
        std::thread::spawn(move || serve(listener, kept, echo));
        (address, token)
    }

    #[test]
    fn a_call_comes_back_unchanged_through_the_host() {
        let (address, token) = host();
        assert_eq!(call(&address, &token, r#"{"call":1}"#).unwrap(), r#"answered {"call":1}"#);
    }

    #[test]
    fn the_host_listens_on_loopback_only() {
        let listener = listen(0).unwrap();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
    }

    #[test]
    fn a_wrong_token_gets_no_answer_and_counts_as_answered_by_nobody() {
        let (address, _) = host();
        let failure = call_once(&address, "not-the-token", "{}").unwrap_err();
        assert!(matches!(failure, HostFailure::Unanswered(_)), "{failure:?}");
    }

    #[test]
    fn a_call_with_no_host_is_not_reached() {
        let free = listen(0).unwrap().local_addr().unwrap().to_string();
        let failure = call_once(&free, "t", "{}").unwrap_err();
        assert!(matches!(failure, HostFailure::NotReached(_)), "{failure:?}");
    }

    #[test]
    fn a_frame_over_the_limit_is_refused_by_name() {
        let mut header = Vec::new();
        header.extend_from_slice(&((MAX_FRAME as u32) + 1).to_be_bytes());
        let mut reader = std::io::Cursor::new(header);
        assert!(matches!(read_frame(&mut reader), Err(FrameError::TooLarge(len)) if len == MAX_FRAME + 1));
    }

    #[test]
    fn tokens_differ_and_compare_only_when_equal() {
        let (one, two) = (new_token(), new_token());
        assert_ne!(one, two);
        assert!(same_token(one.as_bytes(), one.as_bytes()));
        assert!(!same_token(one.as_bytes(), two.as_bytes()));
        assert!(!same_token(b"short", one.as_bytes()));
    }
}
