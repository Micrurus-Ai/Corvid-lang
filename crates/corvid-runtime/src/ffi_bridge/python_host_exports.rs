//! The runner a built server keeps to hold Python for every request
//! (`docs/proposals/a-built-server-keeps-python-warm.md`).
//!
//! The server starts it once, with [`crate::python_host::HOST_ENV`] set to
//! `serve`, only for a program that imports Python. The runtime it built
//! made the Python start check, so a machine without what the program's
//! Python calls need stopped it before this, naming what is missing. It
//! prints the address it listens on and its token as its first line, for
//! the server to hand every route runner, then answers every route
//! runner's Python request until the server closes its input.

use crate::python_host::{listen, serve, HOST_ENV, PORT_ENV, TOKEN_ENV};

/// When the server asks this runner to hold Python, do so until the
/// server ends it; otherwise return.
pub(super) fn serve_when_asked() {
    if std::env::var(HOST_ENV).ok().as_deref() != Some("serve") {
        return;
    }
    super::state::not_a_run_from_now();
    // The server relays this runner's error stream line by line. A key of
    // several lines is recognised only whole, so it is replaced here.
    #[cfg(feature = "python")]
    if let Err(error) = crate::python_plugin::error_stream_to_log() {
        super::route_runner_exports::stop(format!("corvid: {error}"));
    }
    // A first host makes the token; a restarted one is given the first
    // one's, and listens where the first one did, so route runners already
    // running reach it.
    let token = std::env::var(TOKEN_ENV).ok().filter(|token| !token.is_empty()).unwrap_or_else(crate::python_host::new_token);
    let port = std::env::var(PORT_ENV).ok().and_then(|port| port.parse::<u16>().ok()).unwrap_or(0);
    let listener = listen(port).unwrap_or_else(|error| super::route_runner_exports::stop(format!("corvid: the Python host cannot listen on 127.0.0.1:{port}: {error}")));
    let address = listener.local_addr().unwrap_or_else(|error| super::route_runner_exports::stop(format!("corvid: the Python host has no address: {error}")));
    {
        use std::io::Write;
        let mut out = std::io::stdout();
        if writeln!(out, "{address} {token}").and_then(|()| out.flush()).is_err() {
            super::process_end::end_process(0);
        }
    }
    // The server holds this runner's input open while it runs. When it
    // closes, by stopping or by ending, so does this host.
    std::thread::spawn(|| {
        use std::io::Read;
        let mut sink = [0u8; 64];
        while std::io::stdin().read(&mut sink).is_ok_and(|read| read > 0) {}
        super::process_end::end_process(0)
    });
    serve(listener, token, answer, crate::python_host::MAX_WAITING);
    super::process_end::end_process(0)
}

/// Answer one route runner's Python request through the plugin.
#[cfg(feature = "python")]
fn answer(request: &str) -> crate::python_host::HostAnswer {
    crate::python_plugin::answer_for_host(request)
}

/// A runtime built without Python answers every request as unavailable, in
/// the words its own Python calls fail with, never as if Python answered.
#[cfg(not(feature = "python"))]
fn answer(_request: &str) -> crate::python_host::HostAnswer {
    crate::python_host::HostAnswer::Unavailable("this runtime was built without Python support".to_string())
}

