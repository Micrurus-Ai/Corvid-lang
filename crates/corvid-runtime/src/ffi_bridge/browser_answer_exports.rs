//! A browser's answer in a built server's route runner
//! (`docs/proposals/failure-pages-in-a-built-server.md`).
//!
//! The server holds no page of its own. When it is about to answer a
//! request that asked for a page with a failure, or has answered a form
//! posted to an action, it runs the runner once more with
//! `CORVID_BROWSER_ANSWER=1` and one line on standard input: what the
//! request's headers said, and the answer it was about to send
//! ([`BrowserRequest`]). The runner decides through
//! `corvid_runtime::browser_answers`, the one copy `corvid serve` answers
//! from:
//! - it prints the browser's answer as one line of JSON and ends with
//!   [`ANSWER_EXIT`](super::route_runner_exports::ANSWER_EXIT), or
//! - it prints nothing and ends with 0: the server sends its answer as it
//!   was.
//!
//! The ways to sign in and the configured public address are the ones
//! signing in uses, from the program's `identity` block.

use serde::Deserialize;

use super::route_runner_exports::{sign_in_context, stop, RouteTable, ANSWER_EXIT};
use crate::browser_answers::{self, Answered, Asked};

/// What the server hands over. A header that was sent more than once is
/// absent, as `corvid serve` reads it.
#[derive(Deserialize)]
struct BrowserRequest {
    method: String,
    /// The path the request asked for.
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    accept: Option<String>,
    #[serde(default)]
    content_type: Option<String>,
    #[serde(default)]
    referer: Option<String>,
    #[serde(default)]
    host: Option<String>,
    status: u16,
    #[serde(default)]
    answer_content_type: Option<String>,
    #[serde(default)]
    body: String,
    /// The action the request called, when it called one.
    #[serde(default)]
    action: Option<String>,
    /// Whether the action's answer is a declared error it returned.
    #[serde(default)]
    returned_error: bool,
}

/// Answer the server's question when this run was started for one, and end
/// the run; return when it was not.
pub(super) fn answer_when_asked(table: &RouteTable) {
    if std::env::var("CORVID_BROWSER_ANSWER").ok().as_deref() != Some("1") {
        return;
    }
    let mut line = String::new();
    {
        use std::io::BufRead;
        std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the browser's request could not be read: {error}")));
    }
    let request: BrowserRequest = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the browser's request does not read: {error}")));
    // A program that signs no one in has no way to offer and no configured
    // address; one that does builds them as signing in does.
    let (ways, public_base) = match table.identity.as_ref().filter(|identity| identity.signs_in()) {
        Some(_) => {
            let ctx = sign_in_context(table).unwrap_or_else(|reason| stop(reason));
            (browser_answers::sign_in_ways(ctx.providers.keys()), ctx.public_base_url.clone())
        }
        None => (Vec::new(), None),
    };
    let asked = Asked {
        loading_a_page: request.method == "GET",
        accept: request.accept.as_deref(),
        content_type: request.content_type.as_deref(),
        referer: request.referer.as_deref(),
        host: request.host.as_deref(),
        path: request.path.as_deref(),
    };
    let answered = Answered {
        status: request.status,
        content_type: request.answer_content_type.as_deref(),
        body: &request.body,
        action: request.action.as_deref().map(|action| (action, request.returned_error)),
        // What the action names in `requires`, from the route table, as
        // `corvid serve` reads it from the program.
        permissions: request.action.as_deref().map_or(&[], |action| table.action_permissions(action)),
        may_decide: false,
    };
    let Some(answer) = browser_answers::for_browser(&asked, &answered, &ways, public_base.as_deref()) else {
        std::process::exit(0);
    };
    let line = serde_json::to_string(&answer).unwrap_or_else(|error| stop(format!("the browser's answer does not write: {error}")));
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(line.as_bytes());
    let _ = out.flush();
    std::process::exit(ANSWER_EXIT)
}
