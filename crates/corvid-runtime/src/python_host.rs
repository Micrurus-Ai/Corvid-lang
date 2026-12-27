//! The wire between a built server's route runners and the one runner
//! that holds Python for the whole server (`docs/proposals/a-built-server-keeps-python-warm.md`).
//!
//! A route runner sends the plugin's own request text to the host and
//! gets the plugin's reply text back, unchanged: what crosses is exactly
//! what `python_plugin::request_text` would hand the plugin in-process.
//! The host answers each request through that same `request_text`, so it
//! reaches Python only on the one thread that loads Python.
//!
//! One connection carries one call:
//!
//! 1. The runner sends the token as a frame (a four-byte big-endian
//!    length, then that many bytes), of at most [`TOKEN_MAX`] bytes.
//! 2. The host answers with one byte: [`READY`], [`BUSY`] (too many calls
//!    are waiting; nothing was read, so the runner may try again) or
//!    [`REFUSED`] (the token is wrong). Until the runner reads `READY`, it
//!    has sent nothing of the call, so a failure here never ran anything.
//! 3. The runner sends the request as a frame, of at most [`MAX_FRAME`].
//! 4. The host answers with one kind byte and a frame: the plugin's reply
//!    ([`REPLY`]), or why the host could not give one ([`UNAVAILABLE`],
//!    [`FAILED`], [`TOO_LARGE`]), so an outage in the host comes back as
//!    the same outage it is in-process, never as a Python exception.
//!
//! The host listens on 127.0.0.1 only, compares the token in constant
//! time, gives the token and the request ten seconds each to arrive,
//! keeps at most [`MAX_WAITING`] calls at once, and never logs a request
//! or a reply, since either can hold a secret.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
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

/// The largest request or reply one call carries: 64 MiB. A Python call
/// that sends or returns more is refused by name, never cut short.
pub const MAX_FRAME: usize = 64 * 1024 * 1024;
/// The longest token frame the host reads: a token is 64 hex digits.
pub const TOKEN_MAX: usize = 64;
/// The most calls the host holds at once, waiting or answering. Past it,
/// a runner is told the host is busy and tries again.
pub const MAX_WAITING: usize = 64;
/// How long the host waits for a token, and then for a request.
const ARRIVE_WITHIN: Duration = Duration::from_secs(10);

/// How long a runner turned away as busy has to send its token, which is
/// read only so the connection closes cleanly.
const TURN_AWAY_WITHIN: Duration = Duration::from_secs(1);

/// The host's answer to a token.
pub const READY: u8 = 0;
pub const BUSY: u8 = 1;
pub const REFUSED: u8 = 2;
/// The kind of the host's answer to a request.
pub const REPLY: u8 = 0;
pub const UNAVAILABLE: u8 = 1;
pub const FAILED: u8 = 2;
pub const TOO_LARGE: u8 = 3;

/// How long a route runner keeps trying to reach a host that is not
/// listening, as when it is starting again, before the call is an outage.
/// A host that answers busy is tried until the route's own deadline,
/// when the server ends the runner.
const REACH_FOR: Duration = Duration::from_secs(5);

/// What the host gives back for one request.
#[derive(Debug, PartialEq, Eq)]
pub enum HostAnswer {
    /// The plugin's reply text.
    Reply(String),
    /// Python cannot be used in the host, in its own words (in-process,
    /// `RuntimeError::PythonUnavailable`).
    Unavailable(String),
    /// Another failure before the plugin answered (in-process,
    /// `RuntimeError::Marshal`).
    Failed(String),
}

/// Why a call through the host has no reply from the plugin.
#[derive(Debug, PartialEq, Eq)]
pub enum HostFailure {
    /// The call never reached a host: no host listened, or it closed the
    /// connection before taking the request. Nothing of it ran.
    NotReached(String),
    /// The host refused the connection: its token did not match.
    Refused,
    /// The call reached the host and no answer came back. It may have
    /// run, so it is never sent again.
    Unanswered(String),
    /// A request or reply over [`MAX_FRAME`].
    TooLarge(usize),
    /// The host answered that Python cannot be used there.
    Unavailable(String),
    /// The host answered with another failure before the plugin answered.
    Failed(String),
}

impl std::fmt::Display for HostFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotReached(why) => write!(f, "the server's Python host could not be reached ({why})"),
            Self::Refused => write!(f, "the server's Python host refused this runner's connection, because its token did not match"),
            Self::Unanswered(why) => write!(f, "the server's Python host stopped while answering this call ({why})"),
            Self::TooLarge(len) => write!(f, "a Python call of {len} bytes is over the {MAX_FRAME}-byte limit for one call through the server's Python host"),
            Self::Unavailable(why) | Self::Failed(why) => write!(f, "{why}"),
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

/// Sends `request` to the host at `address` and returns the plugin's
/// reply. A call that never reached a host is tried again while one
/// starts again, for up to [`REACH_FOR`], and while the host is busy; a
/// call that reached one is never tried again.
pub fn call(address: &str, token: &str, request: &str) -> Result<String, HostFailure> {
    if request.len() > MAX_FRAME {
        return Err(HostFailure::TooLarge(request.len()));
    }
    let started = Instant::now();
    loop {
        match call_once(address, token, request) {
            Err(Attempt::Busy) => std::thread::sleep(Duration::from_millis(20)),
            Err(Attempt::Failed(HostFailure::NotReached(_))) if started.elapsed() < REACH_FOR => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(Attempt::Failed(failure)) => return Err(failure),
            Ok(reply) => return Ok(reply),
        }
    }
}

enum Attempt {
    Busy,
    Failed(HostFailure),
}

fn call_once(address: &str, token: &str, request: &str) -> Result<String, Attempt> {
    let not_reached = |e: std::io::Error| Attempt::Failed(HostFailure::NotReached(e.to_string()));
    let mut stream = TcpStream::connect(address).map_err(not_reached)?;
    let _ = stream.set_nodelay(true);
    write_frame(&mut stream, token.as_bytes()).map_err(not_reached)?;
    let mut said = [0u8; 1];
    stream.read_exact(&mut said).map_err(not_reached)?;
    match said[0] {
        READY => {}
        BUSY => return Err(Attempt::Busy),
        REFUSED => return Err(Attempt::Failed(HostFailure::Refused)),
        other => return Err(Attempt::Failed(HostFailure::NotReached(format!("the host answered {other}")))),
    }
    // From here the host may be running the call. This runner waits for
    // its answer with no limit of its own: the server ends a runner whose
    // route's deadline passes (`run_handler_admitting`), which also ends
    // this wait, and the host finishes the call and drops its reply.
    let unanswered = |e: std::io::Error| Attempt::Failed(HostFailure::Unanswered(e.to_string()));
    write_frame(&mut stream, request.as_bytes()).map_err(unanswered)?;
    let mut kind = [0u8; 1];
    stream.read_exact(&mut kind).map_err(unanswered)?;
    let body = match read_frame(&mut stream, MAX_FRAME) {
        Ok(body) => String::from_utf8(body).map_err(|e| Attempt::Failed(HostFailure::Unanswered(e.to_string())))?,
        Err(FrameError::TooLarge(len)) => return Err(Attempt::Failed(HostFailure::TooLarge(len))),
        Err(FrameError::Io(e)) => return Err(unanswered(e)),
    };
    match kind[0] {
        REPLY => Ok(body),
        UNAVAILABLE => Err(Attempt::Failed(HostFailure::Unavailable(body))),
        FAILED => Err(Attempt::Failed(HostFailure::Failed(body))),
        TOO_LARGE => Err(Attempt::Failed(HostFailure::TooLarge(body.parse().unwrap_or(MAX_FRAME + 1)))),
        other => Err(Attempt::Failed(HostFailure::Unanswered(format!("the host answered a reply of kind {other}")))),
    }
}

/// Listens on 127.0.0.1 at `port` (0 picks one) for the host.
pub fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
}

/// Answers every connection on `listener` that opens with `token`, one
/// call each, with `answer`. Each connection has its own thread, at most
/// `limit` at once ([`MAX_WAITING`] for a server's host); `answer` is what
/// makes calls take turns. A
/// reply nobody waits for any more is dropped. Returns only when the
/// listener fails.
pub fn serve(listener: TcpListener, token: String, answer: fn(&str) -> HostAnswer, limit: usize) {
    let token = Arc::new(token);
    let held = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if held.fetch_add(1, Ordering::AcqRel) >= limit {
            held.fetch_sub(1, Ordering::AcqRel);
            // The runner is told the host is busy and tries again. What it
            // sent is read before the connection closes: closed with its
            // token unread, the connection is reset, and a runner still
            // writing would read the reset in place of `BUSY`.
            std::thread::spawn(move || turn_away(stream));
            continue;
        }
        let (token, held) = (token.clone(), held.clone());
        std::thread::spawn(move || {
            answer_connection(stream, &token, answer);
            held.fetch_sub(1, Ordering::AcqRel);
        });
    }
}

/// Tells a runner the host is busy, then reads the token it sends, for at
/// most [`TURN_AWAY_WITHIN`], so the connection closes cleanly.
fn turn_away(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(TURN_AWAY_WITHIN));
    if stream.write_all(&[BUSY]).is_ok() {
        let _ = read_frame(&mut stream, TOKEN_MAX);
    }
}

fn answer_connection(mut stream: TcpStream, token: &str, answer: fn(&str) -> HostAnswer) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(ARRIVE_WITHIN));
    // The token is read with its own small limit, before anything else, so
    // a connection without it cannot make the host hold a large buffer.
    let Ok(offered) = read_frame(&mut stream, TOKEN_MAX) else { return };
    if !same_token(&offered, token.as_bytes()) {
        let _ = stream.write_all(&[REFUSED]);
        return;
    }
    if stream.write_all(&[READY]).is_err() {
        return;
    }
    let request = match read_frame(&mut stream, MAX_FRAME) {
        Ok(request) => request,
        Err(FrameError::TooLarge(len)) => {
            let _ = write_answer(&mut stream, TOO_LARGE, len.to_string().as_bytes());
            return;
        }
        Err(FrameError::Io(_)) => return,
    };
    let Ok(request) = String::from_utf8(request) else { return };
    // A call may take as long as its route allows; the reply is written,
    // never read, so no time limit applies past here.
    let _ = stream.set_read_timeout(None);
    let (kind, body) = match answer(&request) {
        HostAnswer::Reply(reply) if reply.len() > MAX_FRAME => (TOO_LARGE, reply.len().to_string()),
        HostAnswer::Reply(reply) => (REPLY, reply),
        HostAnswer::Unavailable(why) => (UNAVAILABLE, why),
        HostAnswer::Failed(why) => (FAILED, why),
    };
    let _ = write_answer(&mut stream, kind, body.as_bytes());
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
    corvid_hex::encode(&bytes)
}

enum FrameError {
    TooLarge(usize),
    Io(std::io::Error),
}

fn write_answer(stream: &mut impl Write, kind: u8, body: &[u8]) -> std::io::Result<()> {
    stream.write_all(&[kind])?;
    write_frame(stream, body)
}

fn write_frame(stream: &mut impl Write, bytes: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(bytes.len()).map_err(|_| std::io::Error::other("frame too long"))?;
    // One write, so a frame is never sent in two parts the other side can
    // answer between.
    let mut frame = Vec::with_capacity(4 + bytes.len());
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(bytes);
    stream.write_all(&frame)?;
    stream.flush()
}

/// Reads one frame of at most `limit` bytes. A longer one is refused
/// before anything of it is held.
fn read_frame(stream: &mut impl Read, limit: usize) -> Result<Vec<u8>, FrameError> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).map_err(FrameError::Io)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > limit {
        return Err(FrameError::TooLarge(len));
    }
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes).map_err(FrameError::Io)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo(request: &str) -> HostAnswer {
        match request {
            "no python" => HostAnswer::Unavailable("this program calls Python, and no Python 3 shared library was found".into()),
            "marshal" => HostAnswer::Failed("python plugin reply: not JSON".into()),
            _ => HostAnswer::Reply(format!("answered {request}")),
        }
    }

    fn host() -> (String, String) {
        host_holding(MAX_WAITING)
    }

    fn host_holding(limit: usize) -> (String, String) {
        let listener = listen(0).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let token = new_token();
        let kept = token.clone();
        std::thread::spawn(move || serve(listener, kept, echo, limit));
        (address, token)
    }

    #[test]
    fn a_host_holding_its_limit_says_busy_and_a_retry_is_answered() {
        let (address, token) = host_holding(1);
        // One connection held open after READY fills the host.
        let mut first = TcpStream::connect(&address).unwrap();
        write_frame(&mut first, token.as_bytes()).unwrap();
        let mut said = [0u8; 1];
        first.read_exact(&mut said).unwrap();
        assert_eq!(said[0], READY);
        // A second one is told the host is busy, before it sends anything.
        assert!(matches!(call_once(&address, &token, "{}"), Err(Attempt::Busy)));
        // Once the first ends, a call that keeps trying is answered.
        let waiting = {
            let (address, token) = (address.clone(), token.clone());
            std::thread::spawn(move || call(&address, &token, "after"))
        };
        std::thread::sleep(Duration::from_millis(100));
        drop(first);
        assert_eq!(waiting.join().unwrap().unwrap(), "answered after");
    }

    #[test]
    fn a_full_host_is_always_heard_as_busy() {
        let (address, token) = host_holding(1);
        let mut first = TcpStream::connect(&address).unwrap();
        write_frame(&mut first, token.as_bytes()).unwrap();
        let mut said = [0u8; 1];
        first.read_exact(&mut said).unwrap();
        assert_eq!(said[0], READY);
        // Every caller turned away must read `BUSY`, never a reset
        // connection, however its token and the host's answer cross.
        for attempt in 0..500 {
            match call_once(&address, &token, "{}") {
                Err(Attempt::Busy) => {}
                Err(Attempt::Failed(failure)) => panic!("attempt {attempt} was not told busy: {failure:?}"),
                Ok(reply) => panic!("attempt {attempt} was answered while the host was full: {reply}"),
            }
        }
    }

    #[test]
    fn a_call_comes_back_unchanged_through_the_host() {
        let (address, token) = host();
        assert_eq!(call(&address, &token, r#"{"call":1}"#).unwrap(), r#"answered {"call":1}"#);
    }

    #[test]
    fn an_outage_in_the_host_comes_back_as_the_same_outage() {
        let (address, token) = host();
        assert!(matches!(call(&address, &token, "no python"), Err(HostFailure::Unavailable(why)) if why.starts_with("this program calls Python")));
        assert!(matches!(call(&address, &token, "marshal"), Err(HostFailure::Failed(_))));
    }

    #[test]
    fn the_host_listens_on_loopback_only() {
        let listener = listen(0).unwrap();
        assert!(listener.local_addr().unwrap().ip().is_loopback());
    }

    #[test]
    fn a_wrong_token_is_refused_and_says_so() {
        let (address, _) = host();
        let failure = call(&address, &"0".repeat(64), "{}").unwrap_err();
        assert_eq!(failure, HostFailure::Refused);
        assert!(failure.to_string().contains("token did not match"));
    }

    #[test]
    fn a_call_with_no_host_is_not_reached() {
        let free = listen(0).unwrap().local_addr().unwrap().to_string();
        assert!(matches!(call_once(&free, "t", "{}"), Err(Attempt::Failed(HostFailure::NotReached(_)))));
    }

    #[test]
    fn a_token_frame_over_its_limit_is_dropped_before_it_is_held() {
        let (address, _) = host();
        // A 1 GiB length where the token goes: the host closes without
        // reading it or answering.
        let mut stream = TcpStream::connect(&address).unwrap();
        stream.write_all(&(1u32 << 30).to_be_bytes()).unwrap();
        let mut said = Vec::new();
        let _ = stream.read_to_end(&mut said);
        assert!(said.is_empty(), "the host answered a token frame over its limit: {said:?}");
        // One byte over the token's limit is refused the same way.
        let mut stream = TcpStream::connect(&address).unwrap();
        write_frame(&mut stream, &[b'a'; TOKEN_MAX + 1]).unwrap();
        let mut said = Vec::new();
        let _ = stream.read_to_end(&mut said);
        assert!(said.is_empty(), "the host answered a 65-byte token: {said:?}");
    }

    #[test]
    fn a_frame_over_the_limit_is_refused_by_name() {
        let mut header = Vec::new();
        header.extend_from_slice(&((MAX_FRAME as u32) + 1).to_be_bytes());
        let mut reader = std::io::Cursor::new(header);
        assert!(matches!(read_frame(&mut reader, MAX_FRAME), Err(FrameError::TooLarge(len)) if len == MAX_FRAME + 1));
        assert!(HostFailure::TooLarge(MAX_FRAME + 1).to_string().contains("limit for one call"));
    }

    #[test]
    fn tokens_differ_and_compare_only_when_equal() {
        let (one, two) = (new_token(), new_token());
        assert_eq!(one.len(), TOKEN_MAX);
        assert_ne!(one, two);
        assert!(same_token(one.as_bytes(), one.as_bytes()));
        assert!(!same_token(one.as_bytes(), two.as_bytes()));
        assert!(!same_token(b"short", one.as_bytes()));
    }
}
