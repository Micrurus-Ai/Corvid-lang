//! A program calls an HTTPS API signed by its company's own certificate
//! authority, declared in `corvid.toml` (`[http] trust`), and gives the
//! same answer or the same refusal on the interpreter and as a built
//! program: a declared authority verifies the server and the call
//! succeeds; an undeclared one fails the call, saying no trusted authority
//! signed the certificate; a declared file that is missing refuses the
//! start, naming it. A program built with `corvid build` carries the
//! authority beside it and trusts it started from anywhere.
//!
//! The authority, the server it signed and the proxy that reaches it under
//! a public name are in `company_authority`, shared with the test that
//! model providers and MCP servers trust it too.

mod company_authority;

use company_authority::{make_authority, said, sentence_from, with_network, Seen, Server};
use std::path::Path;
use std::process::{Command, Output};

const HOST: &str = "api.internal.example";

/// The inventory API's answer to every request.
fn stock(_line: &str, _body: &str) -> (&'static str, String) {
    ("application/json", r#"{"sku":"bolt-7","count":42}"#.to_string())
}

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
    let authority = make_authority("Company Authority", &[HOST]);
    let server = Server::start(&authority, stock);
    let project = project(TRUSTING, Some(&authority.pem));
    for (engine, output, seen) in on_both_engines(project.path(), &server) {
        assert!(output.status.success(), "{engine}: {}", said(&output));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "bolt-7 42", "{engine}: {}", said(&output));
        assert_eq!(seen, [Seen::Request("GET /v1/stock/bolt-7 HTTP/1.1".to_string())], "{engine}");
    }
}

#[test]
fn an_undeclared_authority_is_refused_alike_and_nothing_is_sent() {
    let authority = make_authority("Company Authority", &[HOST]);
    let server = Server::start(&authority, stock);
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
    let declared = make_authority("Company Authority", &[HOST]);
    let other = make_authority("Some Other Authority", &[HOST]);
    let server = Server::start(&other, stock);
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
    let authority = make_authority("Company Authority", &[HOST]);
    let server = Server::start(&authority, stock);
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
    let authority = make_authority("Company Authority", &[HOST]);
    let server = Server::start(&authority, stock);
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
