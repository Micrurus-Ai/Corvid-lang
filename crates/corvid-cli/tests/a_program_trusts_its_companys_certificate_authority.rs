//! A program calls an HTTPS API signed by its company's own certificate
//! authority, declared in `corvid.toml` (`[http] trust`), and gives the
//! same answer or the same refusal on the interpreter and as a built
//! program: a declared authority verifies the server and the call
//! succeeds; an undeclared one fails the call, saying no trusted authority
//! signed the certificate; a declared file that is missing refuses the
//! start, naming it. A program built with `corvid build` carries the
//! authority beside it and trusts it started from anywhere.
//!
//! The authority and the server's certificate are made by the test. The
//! server is reached under a public name (`api.internal.example`) through
//! a loopback proxy that takes the `CONNECT` and answers the TLS itself,
//! so the egress policy and the SSRF block see the public name, as in
//! production. Nothing in the runtime lets a loopback address through, and
//! nothing turns verification off.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const HOST: &str = "api.internal.example";

const PROGRAM: &str = r#"
effect http_read:
    cost: 1.0

type Stock:
    sku: String
    count: Int

connector inventory:
    base_url: "https://api.internal.example"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation stock(sku: String) -> Stock uses http_read:
        GET "/v1/stock/{sku}"

agent main() -> String:
    found = stock("bolt-7")
    return found.sku + " " + found.count.to_string()
"#;

/// A certificate authority made for one test, and a server certificate for
/// `HOST` it signed.
struct Authority {
    pem: String,
    server_chain: Vec<rustls::pki_types::CertificateDer<'static>>,
    server_key: Vec<u8>,
}

fn make_authority(name: &str) -> Authority {
    let authority_key = rcgen::KeyPair::generate().unwrap();
    let mut authority = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    authority.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    authority.key_usages = vec![rcgen::KeyUsagePurpose::KeyCertSign, rcgen::KeyUsagePurpose::DigitalSignature];
    authority.distinguished_name.push(rcgen::DnType::CommonName, name);
    let authority = authority.self_signed(&authority_key).unwrap();
    let server_key = rcgen::KeyPair::generate().unwrap();
    let server = rcgen::CertificateParams::new(vec![HOST.to_string()]).unwrap();
    let server = server.signed_by(&server_key, &authority, &authority_key).unwrap();
    Authority { pem: authority.pem(), server_chain: vec![server.der().clone()], server_key: server_key.serialize_der() }
}

/// What the server saw on one connection.
#[derive(Debug, Clone, PartialEq)]
enum Seen {
    /// The TLS handshake completed and this request line arrived.
    Request(String),
    /// The client gave up during the handshake: it did not trust the
    /// certificate. Nothing was sent.
    HandshakeRefused,
}

/// The loopback proxy and HTTPS server: its proxy URL and what it saw.
struct Server {
    proxy: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Server {
    fn start(authority: &Authority) -> Server {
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
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&seen);
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                let Ok(socket) = socket else { continue };
                let config = Arc::clone(&config);
                let kept = Arc::clone(&kept);
                std::thread::spawn(move || {
                    if let Some(seen) = serve_one(socket, config) {
                        kept.lock().unwrap().push(seen);
                    }
                });
            }
        });
        Server { proxy, seen }
    }

    fn take(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

/// Take one `CONNECT`, then answer the TLS and one request on the tunnel.
fn serve_one(mut socket: TcpStream, config: Arc<rustls::ServerConfig>) -> Option<Seen> {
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
    assert!(head.starts_with(&format!("CONNECT {HOST}:443 ")), "the client asks for the public name: {head}");
    socket.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").ok()?;

    let connection = rustls::ServerConnection::new(config).unwrap();
    let mut tls = rustls::StreamOwned::new(connection, socket);
    let mut reader = BufReader::new(&mut tls);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.is_empty() {
        return Some(Seen::HandshakeRefused);
    }
    loop {
        let mut header = String::new();
        match reader.read_line(&mut header) {
            Ok(0) | Err(_) => break,
            Ok(_) if header == "\r\n" => break,
            Ok(_) => {}
        }
    }
    let body = r#"{"sku":"bolt-7","count":42}"#;
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    tls.write_all(reply.as_bytes()).ok()?;
    tls.conn.send_close_notify();
    let _ = tls.flush();
    Some(Seen::Request(line.trim_end().to_string()))
}

/// A project holding the program, `corvid.toml` and, when given, the
/// authority at `certs/company-ca.pem`.
fn project(manifest: &str, authority_pem: Option<&str>) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src/main.cor"), PROGRAM).unwrap();
    std::fs::write(project.path().join("corvid.toml"), manifest).unwrap();
    if let Some(pem) = authority_pem {
        std::fs::create_dir_all(project.path().join("certs")).unwrap();
        std::fs::write(project.path().join("certs/company-ca.pem"), pem).unwrap();
    }
    project
}

const TRUSTING: &str = "[http]\nallow = [\"api.internal.example\"]\ntrust = [\"certs/company-ca.pem\"]\n";
const NOT_TRUSTING: &str = "[http]\nallow = [\"api.internal.example\"]\n";

/// The network settings every run takes: HTTPS goes through the test's
/// proxy; nothing else from the machine's environment.
fn with_network(command: &mut Command, proxy: &str) {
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

/// `corvid run` of the project's program on `target`.
fn run(project: &Path, target: &str, proxy: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .current_dir(project)
        .args(["run", "src/main.cor", "--target", target, "--mode", "real"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .env_remove("CORVID_HTTP_ALLOW")
        .env_remove("CORVID_CONNECTOR_MODE");
    with_network(&mut command, proxy);
    command.output().unwrap()
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// From `from` to the end of the line in what a run said, so the two
/// engines' sentences can be compared without what each puts before them.
fn sentence_from<'a>(output: &'a str, from: &str) -> Option<&'a str> {
    let at = output.find(from)?;
    Some(output[at..].lines().next().unwrap_or_default())
}

/// The program run on the interpreter, then as a built program, against
/// one server; what each said and what the server saw for each.
fn on_both_engines(project: &Path, server: &Server) -> [(&'static str, Output, Vec<Seen>); 2] {
    corvid_test_paths::linked_test_tools_staticlib();
    server.take();
    let interpreted = run(project, "interpreter", &server.proxy);
    let seen_by_interpreter = server.take();
    let built = run(project, "native", &server.proxy);
    let seen_by_built = server.take();
    assert!(!said(&built).contains("running via interpreter"), "the program ran natively: {}", said(&built));
    [("interpreter", interpreted, seen_by_interpreter), ("built program", built, seen_by_built)]
}

#[test]
fn a_declared_authority_verifies_the_server_on_both_engines() {
    let authority = make_authority("Company Authority");
    let server = Server::start(&authority);
    let project = project(TRUSTING, Some(&authority.pem));
    for (engine, output, seen) in on_both_engines(project.path(), &server) {
        assert!(output.status.success(), "{engine}: {}", said(&output));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "bolt-7 42", "{engine}: {}", said(&output));
        assert_eq!(seen, [Seen::Request("GET /v1/stock/bolt-7 HTTP/1.1".to_string())], "{engine}");
    }
}

#[test]
fn an_undeclared_authority_is_refused_alike_and_nothing_is_sent() {
    let authority = make_authority("Company Authority");
    let server = Server::start(&authority);
    // The project trusts nothing of its own: the server's authority is
    // not among the built-in roots.
    let project = project(NOT_TRUSTING, Some(&authority.pem));
    let mut sentences = Vec::new();
    for (engine, output, seen) in on_both_engines(project.path(), &server) {
        let said = said(&output);
        assert!(!output.status.success(), "{engine}: {said}");
        let sentence = sentence_from(&said, "GET `https://api.internal.example/v1/stock/bolt-7` was not sent")
            .unwrap_or_else(|| panic!("{engine} says the request was not sent and why: {said}"))
            .to_string();
        assert!(sentence.contains("no trusted certificate authority signed"), "{engine}: {sentence}");
        assert!(sentence.contains("trust = [\"certs/company-ca.pem\"]"), "{engine} gives the line that trusts it: {sentence}");
        assert!(seen.iter().all(|seen| *seen == Seen::HandshakeRefused) && !seen.is_empty(), "{engine}: no request crossed: {seen:?}");
        sentences.push(sentence);
    }
    assert_eq!(sentences[0], sentences[1], "both engines say the same sentence");
}

#[test]
fn another_authority_than_the_declared_one_is_refused() {
    // The project trusts its own authority; the server shows one signed
    // by a different one. Declaring one authority trusts that one only.
    let declared = make_authority("Company Authority");
    let other = make_authority("Some Other Authority");
    let server = Server::start(&other);
    let project = project(TRUSTING, Some(&declared.pem));
    for (engine, output, seen) in on_both_engines(project.path(), &server) {
        let said = said(&output);
        assert!(!output.status.success(), "{engine}: {said}");
        assert!(said.contains("no trusted certificate authority signed"), "{engine}: {said}");
        assert!(!seen.iter().any(|seen| matches!(seen, Seen::Request(_))), "{engine}: {seen:?}");
    }
}

#[test]
fn a_missing_trust_file_refuses_the_start_on_both_engines() {
    let authority = make_authority("Company Authority");
    let server = Server::start(&authority);
    let project = project(TRUSTING, None);
    let mut sentences = Vec::new();
    for (engine, output, seen) in on_both_engines(project.path(), &server) {
        let said = said(&output);
        assert!(!output.status.success(), "{engine}: {said}");
        let sentence = sentence_from(&said, "`[http] trust` names `certs/company-ca.pem`, which cannot be read")
            .unwrap_or_else(|| panic!("{engine} names the missing file: {said}"));
        sentences.push(sentence.split(" (`").next().unwrap_or_default().to_string());
        assert!(seen.is_empty(), "{engine}: nothing was attempted: {seen:?}");
    }
    assert_eq!(sentences[0], sentences[1], "both engines say the same sentence");
}

#[test]
fn a_built_program_carries_its_authority_and_trusts_it_from_anywhere() {
    let authority = make_authority("Company Authority");
    let server = Server::start(&authority);
    let project = project(TRUSTING, Some(&authority.pem));
    let build = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project.path())
        .args(["build", "src/main.cor"])
        .env("CORVID_RUNTIME_STATICLIB_OVERRIDE", corvid_test_paths::linked_test_tools_staticlib())
        .output()
        .unwrap();
    assert!(build.status.success(), "{}", said(&build));
    assert!(said(&build).contains("placed certificate authority"), "the build says it placed the authority: {}", said(&build));
    let bin = project.path().join("target/bin");
    assert_eq!(std::fs::read_to_string(bin.join("certs/company-ca.pem")).unwrap(), authority.pem);

    // Started from another directory with no configuration named: it reads
    // the `corvid.toml` and the authority beside it.
    let elsewhere = tempfile::tempdir().unwrap();
    let binary = bin.join(if cfg!(windows) { "main.exe" } else { "main" });
    let mut command = Command::new(&binary);
    command
        .current_dir(elsewhere.path())
        .env("CORVID_CONNECTOR_MODE", "real")
        .env("CORVID_HTTP_ALLOW", HOST);
    with_network(&mut command, &server.proxy);
    let started = command.output().unwrap();
    assert!(started.status.success(), "{}", said(&started));
    assert_eq!(String::from_utf8_lossy(&started.stdout).trim(), "bolt-7 42", "{}", said(&started));
    assert_eq!(server.take(), [Seen::Request("GET /v1/stock/bolt-7 HTTP/1.1".to_string())]);

    // Without the authority beside it, it refuses to start, naming it.
    std::fs::remove_file(bin.join("certs/company-ca.pem")).unwrap();
    let mut command = Command::new(&binary);
    command
        .current_dir(elsewhere.path())
        .env("CORVID_CONNECTOR_MODE", "real")
        .env("CORVID_HTTP_ALLOW", HOST);
    with_network(&mut command, &server.proxy);
    let refused = command.output().unwrap();
    assert!(!refused.status.success(), "{}", said(&refused));
    assert!(said(&refused).contains("`[http] trust` names `certs/company-ca.pem`, which cannot be read"), "{}", said(&refused));
    assert!(server.take().is_empty());
}
