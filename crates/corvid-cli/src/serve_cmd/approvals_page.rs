//! The page for the person who approves
//! (`docs/proposals/approver-page.md`).
//!
//! `GET /__approvals` answers a program with JSON and a person's browser
//! with this page: each request waiting in their tenant, with what is
//! asked, who asked, how long it has waited and when it expires, the
//! route policy's labels, and Approve and Deny. A request the person made
//! themselves is listed without the buttons, because someone else must
//! decide it; the endpoints refuse it either way.
//!
//! The two forms post to the JSON endpoints. A plain form cannot set the
//! `X-CSRF-Token` header, so each carries the token in the reserved
//! field, as a form posted to an action does. After a decision the
//! browser is shown what happened and a link back to the list.

use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use corvid_types::action_input::CSRF_FORM_FIELD;

/// One request as the page shows it.
pub(super) struct Waiting {
    pub id: String,
    pub action: String,
    pub arguments: Vec<serde_json::Value>,
    pub requester: String,
    pub created_ms: u64,
    pub expires_ms: u64,
    pub risk: String,
    pub data: String,
    pub max_cost: String,
    pub irreversible: bool,
    /// The person reading the page asked for it.
    pub own: bool,
    /// How many times the same request was asked again while it waited.
    pub asked_again: u32,
}

/// What is asked, written as the source wrote it: `CloseAsRefunded(7,
/// "charged twice")`. A record or a list argument is its JSON.
pub(super) fn call_text(action: &str, arguments: &[serde_json::Value]) -> String {
    let written: Vec<String> = arguments.iter().map(|argument| argument.to_string()).collect();
    format!("{action}({})", written.join(", "))
}

/// A span of time in the largest unit that fits: "40 seconds", "1
/// minute", "3 hours".
fn span(ms: u64) -> String {
    let seconds = ms / 1000;
    let (count, unit) = match seconds {
        0..=59 => (seconds, "second"),
        60..=3599 => (seconds / 60, "minute"),
        3600..=86_399 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

/// The page listing `waiting` for `reader`. `csrf` is the token the
/// forms carry; without one they are left out, since a post without it
/// would be refused.
pub(super) fn page(waiting: &[Waiting], reader: &str, csrf: Option<&str>, now_ms: u64) -> Response {
    let mut body = String::new();
    if waiting.is_empty() {
        body.push_str("<p>Nothing is waiting for approval.</p>");
    }
    for request in waiting {
        let mut labels = vec![format!("risk: {}", escape(&request.risk)), format!("data: {}", escape(&request.data)), format!("cost limit: ${}", escape(&request.max_cost))];
        if request.irreversible {
            labels.push("cannot be undone".to_string());
        }
        // The same request asked again is this one request, not another:
        // approving it runs it once.
        match request.asked_again {
            0 => {}
            1 => labels.push("asked again once; it runs once".to_string()),
            n => labels.push(format!("asked again {n} times; it runs once")),
        }
        let when = format!(
            "asked by {} {} ago; {}",
            escape(&request.requester),
            span(now_ms.saturating_sub(request.created_ms)),
            match request.expires_ms.checked_sub(now_ms) {
                Some(left) if left > 0 => format!("expires in {}", span(left)),
                _ => "expired".to_string(),
            }
        );
        let decide = match (request.own, csrf) {
            (true, _) => "<p><em>You asked for this; someone else must decide.</em></p>".to_string(),
            (false, None) => "<p><em>Sign in again to decide this.</em></p>".to_string(),
            (false, Some(token)) => {
                let form = |verb: &str, label: &str| {
                    format!(
                        "<form method=\"post\" action=\"/__approvals/{id}/{verb}\" style=\"display:inline\"><input type=\"hidden\" name=\"{field}\" value=\"{token}\"><button type=\"submit\">{label}</button></form>",
                        id = escape(&request.id),
                        field = CSRF_FORM_FIELD,
                        token = escape(token),
                    )
                };
                format!("<p>{} {}</p>", form("approve", "Approve"), form("deny", "Deny"))
            }
        };
        body.push_str(&format!(
            "<section><h2><code>{call}</code></h2><p>{when}</p><p><small>{labels}</small></p>{decide}</section>",
            call = escape(&call_text(&request.action, &request.arguments)),
            labels = labels.join(" · "),
        ));
    }
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Approvals</title></head><body><main><h1>Approvals</h1><p>Signed in as {reader}.</p>{body}</main></body></html>",
        reader = escape(reader),
    );
    let mut html = html;
    super::with_look(&mut html);
    (StatusCode::OK, Html(html)).into_response()
}

/// The page a browser is shown after its Approve or Deny form: what
/// happened, in the endpoint's own words, and a link back to the list.
/// `decided` is the heading for a decision that went through.
pub(super) async fn decision_page(answer: Response, decided: &str) -> Response {
    let status = answer.status();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    let text = |key: &str| match json.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    // A request to a route that answers a page returned a document. It is
    // shown as the page it is, in a frame that can run nothing and reach
    // nothing of the reviewer's, and never as its markup.
    if status.is_success() && text("result_kind") == "page" {
        let heading = if text("status") == "not_needed" { "No approval was needed".to_string() } else { decided.to_string() };
        let said = if text("status") == "not_needed" { format!("{}. It answered with this page:", text("detail")) } else { "The request ran. It answered with this page:".to_string() };
        let mut answered = text("result");
        super::with_look(&mut answered);
        let mut html = format!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{h}</title></head><body><main><h1>{h}</h1><p>{d}</p><iframe sandbox title=\"What the request answered\" srcdoc=\"{page}\" style=\"border:1px solid rgba(128,128,128,.3);border-radius:12px;height:28rem;width:100%\"></iframe><p><a href=\"/__approvals\">Back to approvals</a></p></main></body></html>",
            h = escape(&heading),
            d = escape(&said),
            page = escape(&answered),
        );
        super::with_look(&mut html);
        return (status, Html(html)).into_response();
    }
    let (heading, detail) = if status.is_success() && text("status") == "not_needed" {
        // The request ran without reaching what was to be approved.
        ("No approval was needed".to_string(), format!("{}. It returned: {}", text("detail"), text("result")))
    } else if status.is_success() {
        (decided.to_string(), text("result"))
    } else {
        let said = [text("detail"), text("error")].into_iter().find(|said| !said.is_empty());
        ("This was not decided".to_string(), said.unwrap_or_else(|| status.canonical_reason().unwrap_or("refused").to_string()))
    };
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{h}</title></head><body><main><h1>{h}</h1><p>{d}</p><p><a href=\"/__approvals\">Back to approvals</a></p></main></body></html>",
        h = escape(&heading),
        d = escape(&detail),
    );
    let mut html = html;
    super::with_look(&mut html);
    (status, Html(html)).into_response()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting(own: bool) -> Waiting {
        Waiting {
            id: "serve-1".into(),
            action: "CloseAsRefunded".into(),
            arguments: vec![serde_json::json!(7), serde_json::json!("charged <twice>")],
            requester: "hana".into(),
            created_ms: 1_000_000,
            expires_ms: 1_000_000 + 900_000,
            risk: "refund".into(),
            data: "ticket".into(),
            max_cost: "0.0".into(),
            irreversible: true,
            own,
            asked_again: 0,
        }
    }

    #[tokio::test]
    async fn a_request_asked_again_says_so_and_that_it_runs_once() {
        let asked = Waiting { asked_again: 2, ..waiting(false) };
        let html = text_of(page(&[asked], "mo", Some("token"), 1_000_000)).await;
        assert!(html.contains("asked again 2 times; it runs once"), "{html}");
        let once = text_of(page(&[waiting(false)], "mo", Some("token"), 1_000_000)).await;
        assert!(!once.contains("asked again"), "{once}");
    }

    async fn text_of(response: Response) -> String {
        String::from_utf8(axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap()
    }

    #[test]
    fn a_call_is_written_as_the_source_wrote_it() {
        assert_eq!(call_text("CloseAsRefunded", &[serde_json::json!(7), serde_json::json!("charged twice")]), "CloseAsRefunded(7, \"charged twice\")");
        assert_eq!(call_text("Publish", &[]), "Publish()");
    }

    #[test]
    fn a_span_reads_in_its_largest_unit() {
        assert_eq!([span(0), span(1_000), span(59_999)], ["0 seconds", "1 second", "59 seconds"]);
        assert_eq!([span(60_000), span(900_000), span(3_600_000), span(172_800_000)], ["1 minute", "15 minutes", "1 hour", "2 days"]);
    }

    #[tokio::test]
    async fn the_page_shows_what_is_asked_and_lets_a_reviewer_decide() {
        let html = text_of(page(&[waiting(false)], "mo", Some("tok\"en"), 1_000_000 + 120_000)).await;
        // What is asked, escaped, with who asked and the times.
        assert!(html.contains("CloseAsRefunded(7, &quot;charged &lt;twice&gt;&quot;)"), "{html}");
        assert!(html.contains("asked by hana 2 minutes ago; expires in 13 minutes"), "{html}");
        assert!(html.contains("risk: refund · data: ticket · cost limit: $0.0 · cannot be undone"), "{html}");
        // Two forms, each carrying the token in the reserved field.
        assert!(html.contains("action=\"/__approvals/serve-1/approve\"") && html.contains("action=\"/__approvals/serve-1/deny\""), "{html}");
        assert_eq!(html.matches("name=\"corvid_csrf\" value=\"tok&quot;en\"").count(), 2, "{html}");
    }

    #[tokio::test]
    async fn a_request_of_ones_own_and_a_reader_with_no_token_get_no_buttons() {
        let own = text_of(page(&[waiting(true)], "hana", Some("token"), 1_000_000)).await;
        assert!(own.contains("You asked for this; someone else must decide.") && !own.contains("<form"), "{own}");
        let no_token = text_of(page(&[waiting(false)], "mo", None, 1_000_000)).await;
        assert!(!no_token.contains("<form"), "{no_token}");
        let empty = text_of(page(&[], "mo", Some("token"), 0)).await;
        assert!(empty.contains("Nothing is waiting for approval."), "{empty}");
        // A request past its time says so.
        let late = text_of(page(&[waiting(false)], "mo", Some("token"), 9_000_000)).await;
        assert!(late.contains("; expired"), "{late}");
    }

    #[tokio::test]
    async fn the_decision_page_says_what_the_endpoint_said() {
        let approved = (StatusCode::OK, axum::Json(serde_json::json!({"status": "approved", "result": "Ticket 7 refunded"}))).into_response();
        let page = decision_page(approved, "Approved").await;
        assert_eq!(page.status(), StatusCode::OK);
        let html = text_of(page).await;
        assert!(html.contains("<h1>Approved</h1>") && html.contains("Ticket 7 refunded") && html.contains("href=\"/__approvals\""), "{html}");
        // The server's own pages say they are English, for a screen reader.
        assert!(html.starts_with("<!doctype html><html lang=\"en\">"), "{html}");
        let list = text_of(super::page(&[waiting(false)], "mo", None, 1_000_000)).await;
        assert!(list.starts_with("<!doctype html><html lang=\"en\">"), "{list}");

        // A request that answered a page is shown as that page, framed,
        // not as its markup in a paragraph.
        let document = "<!doctype html><html><head><title>Refunded</title></head><body><main><h1>Refunded</h1><p>Ticket 7 & its \"note\"</p></main></body></html>";
        let approved = (StatusCode::OK, axum::Json(serde_json::json!({"status": "approved", "result": document, "result_kind": "page"}))).into_response();
        let html = text_of(decision_page(approved, "Approved").await).await;
        assert!(html.contains("<h1>Approved</h1>") && html.contains("It answered with this page:"), "{html}");
        assert!(html.contains("<iframe sandbox title=\"What the request answered\" srcdoc=\"&lt;!doctype html&gt;"), "{html}");
        assert!(html.contains("Ticket 7 &amp;amp; its &amp;quot;note&amp;quot;") || html.contains("Ticket 7 &amp; its &quot;note&quot;"), "the document is carried whole in the attribute: {html}");
        assert!(!html.contains("<p>&lt;!doctype"), "the markup is not printed as a paragraph: {html}");
        assert!(html.contains("href=\"/__approvals\""), "{html}");

        let refused = (StatusCode::FORBIDDEN, axum::Json(serde_json::json!({"error": "reviewer lacks the approval's required role"}))).into_response();
        let page = decision_page(refused, "Approved").await;
        assert_eq!(page.status(), StatusCode::FORBIDDEN);
        let html = text_of(page).await;
        assert!(html.contains("This was not decided") && html.contains("reviewer lacks the approval's required role"), "{html}");
    }
}
