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
//! - It checks each socket's opening and then watches its session, by the
//!   rules `corvid serve`'s socket follows (`live_socket::same_origin`,
//!   `WatchedSession`). The server writes
//!   `{"socket": n, "host": .., "origin": .., "cookie": ..}` on standard
//!   input when a socket opens (each header's one value, when it has
//!   one), and `{"socket": n, "closed": true}` when it closes. The runner
//!   answers the opening with `{"socket": n, "origin": bool, "state": ..}`,
//!   and each later change with `{"socket": n, "state": ..}`, on a
//!   [`SESSION_LINE`].

use super::route_runner_exports::{session_store, stop, RouteTable, COMMITTED_LINE};
use crate::auth::{SessionCheck, WatchedSession};
use crate::tables::TableEngine;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

/// The server sets it to `1` to start the listening runner.
pub const LIVE_LISTEN_ENV: &str = "CORVID_LIVE_LISTEN";

/// What the listening runner says about a socket. Its opening is answered
/// with whether its origin is the server's own and whether its session is
/// `active` or `ended`; later, `changed` asks the server to authorize the
/// socket's subscriptions again, and `ended` closes the socket with 1008.
pub const SESSION_LINE: &str = "corvid-session: ";

/// One line the server writes.
#[derive(Deserialize)]
struct Told {
    socket: u64,
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    cookie: Option<String>,
    #[serde(default)]
    closed: bool,
}

fn say(socket: u64, state: &str) {
    eprintln!("{SESSION_LINE}{}", json!({ "socket": socket, "state": state }));
}

/// Answer a socket's opening: whether it comes from the server's own pages,
/// and how its session stands.
fn say_opened(socket: u64, origin: bool, state: &str) {
    eprintln!("{SESSION_LINE}{}", json!({ "socket": socket, "origin": origin, "state": state }));
}

fn trace() -> String {
    let mut tag = [0u8; 16];
    let _ = corvid_crypto::fill_random(&mut tag);
    format!("live-auth-{}", corvid_hex::encode(&tag))
}

/// Check one socket's opening, then watch its session until it ends or the
/// server closes it. A program that signs no one in has no session to
/// watch: its server refuses the socket before it asks.
async fn watch(auth: Option<Arc<crate::SessionAuthRuntime>>, socket: u64, origin: bool, cookie: Option<String>) {
    let token = cookie.and_then(|cookie| crate::route_policy::cookie_value(&cookie, crate::route_policy::SESSION_COOKIE));
    let session = auth.zip(token).and_then(|(auth, token)| WatchedSession::watch(auth, token, trace, super::route_runner_exports::now_ms).ok());
    let Some(mut session) = session else {
        say_opened(socket, origin, "ended");
        return;
    };
    say_opened(socket, origin, "active");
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
    // The sessions, and the public address the origin is checked against,
    // as `corvid serve` reads them, when the program signs people in.
    let (auth, public_base) = match table.identity.as_ref().filter(|identity| identity.signs_in()) {
        Some(_) => {
            let context = super::route_runner_exports::sign_in_context(table).unwrap_or_else(|reason| stop(reason));
            (Some(Arc::new(session_store())), context.public_base_url)
        }
        None => (None, None),
    };
    let databases = table.live_databases();
    let names: Vec<String> = databases.iter().map(|database| database.name.clone()).collect();
    super::waiting::wait(&bridge.tokio_handle(), async move {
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
                    let Some(message) = message else { super::process_end::end_process(0) };
                    if let Some(earlier) = watching.remove(&message.socket) {
                        earlier.abort();
                    }
                    if !message.closed {
                        let origin = crate::live_socket::same_origin(message.origin.as_deref(), message.host.as_deref(), public_base.as_deref());
                        watching.insert(message.socket, tokio::spawn(watch(auth.clone(), message.socket, origin, message.cookie)));
                    }
                }
            }
        }
    });
}
