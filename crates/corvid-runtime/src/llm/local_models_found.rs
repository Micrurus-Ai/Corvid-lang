//! Which models Ollama has on this computer, asked once and quickly.
//!
//! `corvid new` asks so it can write the model's name into the new
//! project's `corvid.toml`, and the message for a question nobody
//! recorded asks so it can offer that line. Finding a model never makes
//! Corvid use it: the name goes in the project's file, where the
//! developer sees it (`docs/proposals/a-local-model-answers-what-nobody-recorded.md`).
//!
//! It is one request to the address Ollama listens on, with a short wait,
//! over a plain socket: it can be called from inside a running program or
//! from a command, and a computer with no Ollama answers at once.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use super::ollama::{OLLAMA_DEFAULT_BASE, OLLAMA_MODEL_PREFIX};

/// How long to wait for a connection, and then for the answer. A computer
/// with no Ollama refuses the connection at once, so this is only ever
/// spent on one that is there and slow to answer.
const WAIT: Duration = Duration::from_secs(2);
/// More than any list of models needs; a reply past this is not read.
const MOST: usize = 256 * 1024;

/// The first model Ollama lists, written as a project names it
/// (`ollama:llama3.2:latest`), or `None` when Ollama is not running here,
/// has no models, or does not answer in time.
pub fn first_local_model() -> Option<String> {
    let base = std::env::var("OLLAMA_BASE_URL").unwrap_or_else(|_| OLLAMA_DEFAULT_BASE.to_string());
    let reply = ask_for_models(&base)?;
    first_model_named(&reply).map(|name| format!("{OLLAMA_MODEL_PREFIX}{name}"))
}

/// `GET /api/tags` at `base`, an `http://host:port` address. The body of
/// the reply, or `None` for anything but a prompt answer.
fn ask_for_models(base: &str) -> Option<String> {
    // Only a plain `http://host[:port]` is asked; anything else is not a
    // local Ollama as Corvid knows one.
    let authority = base.strip_prefix("http://")?.split('/').next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().ok()?),
        None => (authority, 80),
    };
    if host.is_empty() {
        return None;
    }
    let address = (host, port).to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&address, WAIT).ok()?;
    stream.set_read_timeout(Some(WAIT)).ok()?;
    stream.set_write_timeout(Some(WAIT)).ok()?;
    // Sent in one write: a request that arrives in pieces can be answered,
    // and the connection closed, before the last piece is sent.
    let request = format!("GET /api/tags HTTP/1.1\r\nHost: {host}\r\nAccept: application/json\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = Vec::new();
    let mut buffer = [0u8; 8192];
    while reply.len() < MOST {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => reply.extend_from_slice(&buffer[..read]),
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&reply).into_owned();
    let (head, body) = text.split_once("\r\n\r\n")?;
    head.lines().next()?.contains(" 200").then(|| body.to_string())
}

/// The first model's name in Ollama's list: `{"models":[{"name":"..."}]}`.
/// The body may arrive in pieces with their lengths between them, so the
/// JSON is taken from its first brace to its last.
fn first_model_named(body: &str) -> Option<String> {
    let json = body.get(body.find('{')?..=body.rfind('}')?)?;
    let listed: serde_json::Value = serde_json::from_str(json).ok()?;
    let name = listed.get("models")?.as_array()?.first()?.get("name")?.as_str()?.trim();
    // A name is written into a file as it is, so only a plain one is taken.
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '/'));
    plain.then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_model_is_read_from_ollamas_list_whole_or_in_pieces() {
        let whole = r#"{"models":[{"name":"llama3.2:latest","size":2019393189},{"name":"qwen2.5:7b"}]}"#;
        assert_eq!(first_model_named(whole).as_deref(), Some("llama3.2:latest"));
        let in_pieces = format!("{:x}\r\n{whole}\r\n0\r\n\r\n", whole.len());
        assert_eq!(first_model_named(&in_pieces).as_deref(), Some("llama3.2:latest"));
        assert_eq!(first_model_named(r#"{"models":[]}"#), None);
        assert_eq!(first_model_named("not json"), None);
        // A name that is not a plain one is never written into a file.
        assert_eq!(first_model_named(r#"{"models":[{"name":"a\"\nunrecorded = \"x"}]}"#), None);
    }

    /// Nothing listening answers at once with nothing found.
    #[test]
    fn a_computer_with_nothing_listening_has_no_model() {
        let started = std::time::Instant::now();
        assert_eq!(ask_for_models("http://127.0.0.1:1"), None);
        assert_eq!(ask_for_models("https://127.0.0.1:1"), None, "only a plain local address is asked");
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    /// A stand-in listening as Ollama does is asked and read.
    #[test]
    fn a_listening_ollama_is_asked_for_its_models() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let read = stream.read(&mut request).unwrap();
            assert!(String::from_utf8_lossy(&request[..read]).starts_with("GET /api/tags "));
            let body = r#"{"models":[{"name":"llama3.2:latest"}]}"#;
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        });
        let body = ask_for_models(&base).expect("answered");
        assert_eq!(first_model_named(&body).as_deref(), Some("llama3.2:latest"));
    }
}
