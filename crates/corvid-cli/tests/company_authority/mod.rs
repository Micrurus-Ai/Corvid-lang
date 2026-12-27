//! A company's own certificate authority and an HTTPS server it signed,
//! for a test of `[http] trust` that holds both engines to the same answer
//! or the same refusal.
//!
//! The authority and the server's certificate are made by the test. The
//! server is reached under public names (`api.internal.example`) through a
//! loopback proxy that takes the `CONNECT` and answers the TLS itself, so
//! the egress policy and the SSRF block see the public name, as in
//! production. Nothing in the runtime lets a loopback address through, and
//! nothing turns verification off.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Condvar, Mutex};

/// A certificate authority made for one test, and a server certificate it
/// signed for the names the server answers.
pub struct Authority {
    pub pem: String,
    hosts: Vec<String>,
    server_chain: Vec<rustls::pki_types::CertificateDer<'static>>,
    server_key: Vec<u8>,
}

/// An authority named `name`, and a server certificate for `hosts`.
pub fn make_authority(name: &str, hosts: &[&str]) -> Authority {
    let authority_key = rcgen::KeyPair::generate().unwrap();
    let mut authority = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    authority.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    authority.key_usages = vec![rcgen::KeyUsagePurpose::KeyCertSign, rcgen::KeyUsagePurpose::DigitalSignature];
    authority.distinguished_name.push(rcgen::DnType::CommonName, name);
    let authority = authority.self_signed(&authority_key).unwrap();
    let server_key = rcgen::KeyPair::generate().unwrap();
    let hosts: Vec<String> = hosts.iter().map(|host| host.to_string()).collect();
    let server = rcgen::CertificateParams::new(hosts.clone()).unwrap();
    let server = server.signed_by(&server_key, &authority, &authority_key).unwrap();
    Authority { pem: authority.pem(), hosts, server_chain: vec![server.der().clone()], server_key: server_key.serialize_der() }
}

/// What the server saw on one connection.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    /// The TLS handshake completed and this request line arrived.
    Request(String),
    /// The client gave up during the handshake: it did not trust the
    /// certificate. Nothing was sent.
    HandshakeRefused,
}

/// What the server answers a request: its content type and body, from the
/// request line and the body sent.
pub type Answer = fn(&str, &str) -> (&'static str, String);

/// The loopback proxy and HTTPS server: its proxy URL and what it saw.
pub struct Server {
    pub proxy: String,
    address: SocketAddr,
    seen: Arc<Mutex<Vec<Seen>>>,
    connections: Arc<(Mutex<Connections>, Condvar)>,
}

impl Server {
    /// A server showing `authority`'s certificate and answering each
    /// request with `answer`.
    pub fn start(authority: &Authority, answer: Answer) -> Server {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                authority.server_chain.clone(),
                rustls::pki_types::PrivatePkcs8KeyDer::from(authority.server_key.clone()).into(),
            )
            .unwrap();
        let config = Arc::new(config);
        let hosts = Arc::new(authority.hosts.clone());
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        let address = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        let connections = Arc::new((Mutex::new(Connections::default()), Condvar::new()));
        let counted = Arc::clone(&connections);
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                let Ok(socket) = socket else { continue };
                // Counted here, in the order connections arrive, so that a
                // connection `take` makes after a client's is counted after
                // the client's.
                {
                    let mut connections = counted.0.lock().unwrap();
                    connections.open += 1;
                    if let Ok(peer) = socket.peer_addr() {
                        connections.arrived.push(peer);
                    }
                }
                let config = Arc::clone(&config);
                let hosts = Arc::clone(&hosts);
                let kept = Arc::clone(&kept);
                let counted = Arc::clone(&counted);
                std::thread::spawn(move || {
                    if let Some(seen) = serve_one(socket, config, &hosts, answer) {
                        kept.lock().unwrap().push(seen);
                    }
                    counted.0.lock().unwrap().open -= 1;
                    counted.1.notify_all();
                });
            }
        });
        Server { proxy, address, seen, connections }
    }

    /// What the server saw since it was last asked, once every connection
    /// made before this call has been answered and recorded. A client that
    /// refuses the certificate has often exited before the server's thread
    /// for its connection notices the handshake ended, so asking at once
    /// could find nothing recorded yet.
    ///
    /// This makes a connection of its own and closes it. Connections are
    /// accepted in the order they arrive, so once that one has arrived every
    /// earlier one has been counted; then it waits for none to be open.
    pub fn take(&self) -> Vec<Seen> {
        let marker = TcpStream::connect(self.address).expect("the test server is listening");
        let marker_address = marker.local_addr().unwrap();
        drop(marker);
        let (state, changed) = &*self.connections;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let mut connections = state.lock().unwrap();
        loop {
            if connections.open == 0 && connections.arrived.contains(&marker_address) {
                connections.arrived.clear();
                break;
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!left.is_zero(), "the test server's connections did not finish: {} still open", connections.open);
            connections = changed.wait_timeout(connections, left.min(std::time::Duration::from_millis(50))).unwrap().0;
        }
        drop(connections);
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

/// The connections the server has accepted: how many are still being
/// answered, and where each came from since `take` last looked.
#[derive(Default)]
struct Connections {
    open: usize,
    arrived: Vec<SocketAddr>,
}

/// Take one `CONNECT`, then answer the TLS and one request on the tunnel.
fn serve_one(mut socket: TcpStream, config: Arc<rustls::ServerConfig>, hosts: &[String], answer: Answer) -> Option<Seen> {
    socket.set_read_timeout(Some(std::time::Duration::from_secs(20))).ok()?;
    // The proxy request, read a byte at a time so nothing of the TLS
    // handshake that follows is taken with it.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if socket.read(&mut byte).ok()? == 0 {
            return None;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).to_string();
    assert!(
        hosts.iter().any(|host| head.starts_with(&format!("CONNECT {host}:443 "))),
        "the client asks for a public name the server answers: {head}"
    );
    socket.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").ok()?;

    let connection = rustls::ServerConnection::new(config).unwrap();
    let mut tls = rustls::StreamOwned::new(connection, socket);
    let mut reader = BufReader::new(&mut tls);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.is_empty() {
        return Some(Seen::HandshakeRefused);
    }
    let mut length = 0usize;
    loop {
        let mut header = String::new();
        match reader.read_line(&mut header) {
            Ok(0) | Err(_) => break,
            Ok(_) if header == "\r\n" => break,
            Ok(_) => {
                if let Some((name, value)) = header.split_once(':') {
                    if name.trim().eq_ignore_ascii_case("content-length") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                }
            }
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).ok()?;
    let line = line.trim_end().to_string();
    let (content_type, reply) = answer(&line, &String::from_utf8_lossy(&body));
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
        reply.len()
    );
    tls.write_all(reply.as_bytes()).ok()?;
    tls.conn.send_close_notify();
    let _ = tls.flush();
    Some(Seen::Request(line))
}

/// The network settings every run takes: HTTPS goes through the test's
/// proxy; nothing else from the machine's environment.
pub fn with_network(command: &mut Command, proxy: &str) {
    command
        .env("HTTPS_PROXY", proxy)
        .env("https_proxy", proxy)
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .env_remove("HTTP_PROXY")
        .env_remove("http_proxy")
        .env_remove("ALL_PROXY")
        .env_remove("all_proxy")
        .env_remove("SSL_CERT_FILE")
        .env_remove("SSL_CERT_DIR")
        .env_remove("CORVID_CONFIG")
        .stdin(Stdio::null());
}

/// Everything a run printed.
pub fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// From `from` to the end of the line in what a run said, so the two
/// engines' sentences can be compared without what each puts before them.
pub fn sentence_from<'a>(output: &'a str, from: &str) -> Option<&'a str> {
    let at = output.find(from)?;
    Some(output[at..].lines().next().unwrap_or_default())
}
