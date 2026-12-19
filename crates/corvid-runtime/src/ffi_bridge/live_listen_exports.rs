//! A built server's listening runner, for a program with a `live` route
//! (`docs/proposals/live-routes-in-a-built-server.md`). The server starts
//! one, with [`LIVE_LISTEN_ENV`] set, and keeps it running. It does two
//! things the generated server cannot:
//!
//! - It hears commits that other processes make on a Postgres database a
//!   live query reads, through the listener `corvid serve` uses
//!   (`share_table_commits`), and writes each as a `corvid-committed:`
//!   line. A route runner's own commits on Postgres reach it the same way;
//!   on SQLite the route runner writes its own line.
//! - It watches the session of each open socket (`WatchedSession`, the rule
//!   `corvid serve`'s socket follows). The server writes
//!   `{"socket": n, "cookie": "<Cookie header>"}` on standard input when a
//!   socket opens, and `{"socket": n, "closed": true}` when it closes; the
//!   runner answers each change with a [`SESSION_LINE`].

use super::route_runner_exports::{session_store, stop, RouteTable, COMMITTED_LINE};
use crate::auth::{SessionCheck, WatchedSession};
use crate::tables::TableEngine;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

/// The server sets it to `1` to start the listening runner.
pub const LIVE_LISTEN_ENV: &str = "CORVID_LIVE_LISTEN";

/// What the listening runner says about a socket's session:
/// `{"socket": n, "state": "active" | "changed" | "ended"}`. `active`
/// answers a socket's opening; `changed` asks the server to authorize the
/// socket's subscriptions again; `ended` closes the socket with 1008.
pub const SESSION_LINE: &str = "corvid-session: ";

/// One line the server writes.
#[derive(Deserialize)]
struct Told {
    socket: u64,
    #[serde(default)]
    cookie: Option<String>,
    #[serde(default)]
    closed: bool,
}

fn say(socket: u64, state: &str) {
    eprintln!("{SESSION_LINE}{}", json!({ "socket": socket, "state": state }));
}

fn trace() -> String {
    let mut tag = [0u8; 16];
    let _ = corvid_crypto::fill_random(&mut tag);
    format!("live-auth-{}", corvid_hex::encode(&tag))
}

/// Watch one socket's session until it ends or the server closes it.
async fn watch(auth: Arc<crate::SessionAuthRuntime>, socket: u64, cookie: String) {
    let token = crate::route_policy::cookie_value(&cookie, crate::route_policy::SESSION_COOKIE);
    let session = token.and_then(|token| WatchedSession::watch(auth, token, trace, super::route_runner_exports::now_ms).ok());
    let Some(mut session) = session else {
        say(socket, "ended");
        return;
    };
    say(socket, "active");
    loop {
        session.changed().await;
        match session.check() {
            SessionCheck::Unchanged => {}
            SessionCheck::Changed => say(socket, "changed"),
            SessionCheck::Ended | SessionCheck::Unreadable => {
                say(socket, "ended");
                return;
            }
        }
    }
}

/// Run the listening runner until the server closes its standard input.
pub(super) fn listen_when_asked(table: &RouteTable) {
    if std::env::var(LIVE_LISTEN_ENV).as_deref() != Ok("1") {
        return;
    }
    let bridge = super::state::bridge_if_initialized()
        .unwrap_or_else(|| stop("internal compiler error: a listening runner started without its runtime".into()));
    let runtime = bridge.corvid_runtime();
    let auth = Arc::new(session_store());
    let databases = table.live_databases();
    let names: Vec<String> = databases.iter().map(|database| database.name.clone()).collect();
    bridge.tokio_handle().block_on(async move {
        let mut commits = runtime.subscribe_table_commits();
        for database in databases {
            let engine = TableEngine::from_declaration(&database.engine, database.tls.as_deref(), database.connections)
                .unwrap_or_else(|| stop(format!("the database `{}` names an engine Corvid does not know", database.name)));
            if let TableEngine::Postgres { tls, .. } = engine {
                if let Err(error) = runtime.share_table_commits(&database.name, &database.location, tls).await {
                    stop(format!("the commits of `{}` could not be heard: {error}", database.name));
                }
            }
        }
        // The server's lines, read off the async runtime.
        let (sender, mut told) = tokio::sync::mpsc::unbounded_channel::<Told>();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<Told>(line.trim()) {
                    Ok(message) => {
                        if sender.send(message).is_err() {
                            break;
                        }
                    }
                    Err(error) => stop(format!("the listening runner's line does not read: {error}")),
                }
            }
        });
        let mut watching: HashMap<u64, tokio::task::JoinHandle<()>> = HashMap::new();
        loop {
            tokio::select! {
                commit = commits.recv() => match commit {
                    Ok(commit) => eprintln!("{COMMITTED_LINE}{}", commit.to_json()),
                    // Missed commits: any table of any database may have changed.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        commits = commits.resubscribe();
                        for name in &names {
                            eprintln!("{COMMITTED_LINE}{}", crate::tables::TableCommit::of_tables(name.clone(), []).to_json());
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => stop("the commit feed closed".into()),
                },
                message = told.recv() => {
                    let Some(message) = message else { std::process::exit(0) };
                    if let Some(earlier) = watching.remove(&message.socket) {
                        earlier.abort();
                    }
                    if !message.closed {
                        if let Some(cookie) = message.cookie {
                            watching.insert(message.socket, tokio::spawn(watch(auth.clone(), message.socket, cookie)));
                        }
                    }
                }
            }
        }
    });
}
