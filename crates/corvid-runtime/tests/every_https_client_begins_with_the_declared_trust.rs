//! Every outgoing HTTPS client a program's runtime makes begins in one
//! place, `HttpTrust::client_builder` (or `blocking_client_builder`) in
//! `crates/corvid-runtime/src/http_trust.rs`, so the certificate
//! authorities `[http] trust` names reach every call a program makes:
//! connectors, model providers, embedders, speech, image and transcription
//! calls, MCP servers over HTTP, the trace exporter and signing in.
//!
//! Before, each of those made its own `reqwest` client, and a company's
//! own model gateway or MCP server was refused even with its authority
//! declared. This test reads the source of every crate and fails on a
//! client begun anywhere else, so a new one cannot quietly leave the
//! declared trust out. The few places listed below are not a program's
//! runtime, and each says why and where its widening is filed.

use std::path::{Path, PathBuf};

/// The one place a client may be begun.
const THE_SHARED_CONSTRUCTOR: &str = "corvid-runtime/src/http_trust.rs";

/// Files outside a program's runtime that begin a client of their own,
/// each with why. A file is listed only while it still begins one.
const OUTSIDE_A_PROGRAMS_RUNTIME: &[(&str, &str)] = &[
    (
        "corvid-cli/src/act_remote.rs",
        "`corvid act --remote` is a command a developer runs against a deployed app, not a program's call; \
         trusting the project's authorities there is filed under \"Complete HTTP client\" in docs/backend-ai-roadmap.md",
    ),
    (
        "corvid-connector-runtime/src/real_client.rs",
        "the `corvid connectors` commands' client, in a crate below corvid-runtime; filed under \"Complete HTTP client\"",
    ),
    (
        "corvid-connector-runtime/src/oauth2_refresh.rs",
        "the `corvid connectors oauth` refresh, in a crate below corvid-runtime; filed under \"Complete HTTP client\"",
    ),
    ("corvid-connector-runtime/src/github_real.rs", "unit tests of the GitHub connector against a local mock"),
    ("corvid-connector-runtime/src/gmail_real.rs", "unit tests of the Gmail connector against a local mock"),
    ("corvid-connector-runtime/src/slack_real.rs", "unit tests of the Slack connector against a local mock"),
    (
        "corvid-shadow-daemon/src/exports/otel.rs",
        "the shadow daemon is a separate service, not a program's runtime; filed under \"Complete HTTP client\"",
    ),
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("crates directory").to_path_buf()
}

fn rust_files_under(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files_under(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// Whether `line` begins a `reqwest` client: `Client::builder()`,
/// `Client::new()`, `Client::default()`, `ClientBuilder::new()` or the
/// one-call `reqwest::get(...)`, which makes a client of its own. A bare
/// `Client::` counts in a file that uses `reqwest`, so `use
/// reqwest::blocking::Client;` then `Client::builder()` is caught too.
fn begins_a_client(line: &str, file_uses_reqwest: bool) -> bool {
    let code = line.split("//").next().unwrap_or_default();
    if code.contains("reqwest::get(") || code.contains("reqwest::blocking::get(") || code.contains("ClientBuilder::new(") {
        return true;
    }
    if !file_uses_reqwest {
        return false;
    }
    ["Client::builder(", "Client::new(", "Client::default("].iter().any(|call| {
        code.match_indices(call).any(|(at, _)| {
            // `HttpClient::new()` and the like are other types.
            !code[..at].chars().last().is_some_and(|before| before.is_alphanumeric() || before == '_')
        })
    })
}

fn relative(path: &Path) -> String {
    path.strip_prefix(crates_dir()).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

#[test]
fn no_https_client_is_begun_outside_the_shared_constructor() {
    let mut files = Vec::new();
    let Ok(crates) = std::fs::read_dir(crates_dir()) else { panic!("cannot read the crates directory") };
    for krate in crates.flatten() {
        rust_files_under(&krate.path().join("src"), &mut files);
    }
    assert!(files.len() > 100, "the scan found the workspace's source: {} files", files.len());

    let mut outside = Vec::new();
    let mut listed_and_still_begun = Vec::new();
    let mut shared_constructor_found = false;
    for file in &files {
        let name = relative(file);
        let source = std::fs::read_to_string(file).unwrap_or_default();
        let uses_reqwest = source.contains("reqwest");
        let lines: Vec<(usize, &str)> =
            source.lines().enumerate().filter(|(_, line)| begins_a_client(line, uses_reqwest)).collect();
        if lines.is_empty() {
            continue;
        }
        if name == THE_SHARED_CONSTRUCTOR {
            shared_constructor_found = true;
        } else if OUTSIDE_A_PROGRAMS_RUNTIME.iter().any(|(listed, _)| *listed == name) {
            listed_and_still_begun.push(name);
        } else {
            for (index, line) in lines {
                outside.push(format!("{name}:{}: {}", index + 1, line.trim()));
            }
        }
    }
    assert!(shared_constructor_found, "the shared constructor is in {THE_SHARED_CONSTRUCTOR}");
    assert!(
        outside.is_empty(),
        "an HTTPS client is begun outside `HttpTrust::client_builder`, so it would leave out the certificate \
         authorities `[http] trust` names. Begin it with `trust.client_builder()` (or `blocking_client_builder()`) \
         and pass the runtime's trust to it:\n{}",
        outside.join("\n")
    );
    for (listed, why) in OUTSIDE_A_PROGRAMS_RUNTIME {
        assert!(
            listed_and_still_begun.iter().any(|name| name == listed),
            "{listed} is listed as beginning its own client ({why}), but no longer does: take it off the list"
        );
    }
}

#[test]
fn the_scan_catches_each_way_of_beginning_a_client() {
    for line in [
        "let client = reqwest::Client::builder().build();",
        "client: reqwest::Client::new(),",
        "let client = Client::builder()",
        "reqwest::blocking::Client::default()",
        "let builder = reqwest::ClientBuilder::new();",
        "let body = reqwest::get(url).await?;",
    ] {
        assert!(begins_a_client(line, true), "{line}");
    }
    for line in ["let client = HttpClient::new();", "// reqwest::Client::builder() in a comment", "let c = trust.client_builder();"] {
        assert!(!begins_a_client(line, true), "{line}");
    }
    assert!(!begins_a_client("let c = Client::new();", false), "a file without reqwest has some other `Client`");
}
