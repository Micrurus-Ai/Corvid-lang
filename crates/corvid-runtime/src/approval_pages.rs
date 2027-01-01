//! The pages for the person who approves
//! (`docs/proposals/approver-page.md`), drawn for `corvid serve` and for a
//! built server's route runner alike.
//!
//! `GET /__approvals` answers a program with JSON and a person's browser
//! with [`list_page`]: each request waiting in their tenant, with what is
//! asked, who asked, how long it has waited and when it expires, the
//! route policy's labels, and Approve and Deny. A request the person made
//! themselves is listed without the buttons, because someone else must
//! decide it; the endpoints refuse it either way.
//!
//! The two forms post to the JSON endpoints. A plain form cannot set the
//! `X-CSRF-Token` header, so each carries the token in the reserved
//! field, as a form posted to an action does. After a decision the
//! browser is shown [`decision_page`]: what happened and a link back to
//! the list.

use corvid_types::action_input::CSRF_FORM_FIELD;

/// One request as the page shows it.
pub struct Waiting {
    pub id: String,
    pub action: String,
    pub arguments: Vec<serde_json::Value>,
    pub requester: String,
    pub created_ms: u64,
    pub expires_ms: u64,
    pub risk: String,
    pub data: String,
    /// The cost limit its policy declares.
    pub max_cost: corvid_decimal::Decimal,
    pub irreversible: bool,
    /// The person reading the page asked for it.
    pub own: bool,
    /// How many times the same request was asked again while it waited.
    pub asked_again: u32,
}

use crate::approval_decisions::call_text;
use crate::browser_answers::GaveBack;

/// Each request waiting in `tenant`, as the page shows it to the person
/// `reader` (their actor id): who asked, by the name they signed in with
/// (`auth`, when the program signs people in), and whether `reader` asked
/// it themselves.
pub fn waiting_rows(
    queue: &crate::approval_queue::ApprovalQueueRuntime,
    auth: Option<&crate::SessionAuthRuntime>,
    reader: &str,
    tenant: &str,
) -> Result<Vec<Waiting>, crate::RuntimeError> {
    Ok(crate::approval_decisions::waiting(queue, tenant)?
        .into_iter()
        .map(|(r, arguments)| Waiting {
            own: r.requester_actor_id == reader,
            asked_again: queue.asked_again(&r.id).unwrap_or(0),
            id: r.id,
            action: r.action,
            arguments,
            // Who asked, by the name they signed in with: an id such as
            // `dev:ana` only when no name is known.
            requester: auth
                .and_then(|auth| auth.get_actor(&r.requester_actor_id).ok().flatten())
                .map(|person| person.display_name)
                .filter(|name| !name.trim().is_empty())
                .unwrap_or(r.requester_actor_id),
            created_ms: r.created_ms,
            expires_ms: r.expires_ms,
            risk: r.risk_level,
            data: r.data_class,
            max_cost: r.max_cost_usd,
            irreversible: r.irreversible,
        })
        .collect())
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

/// An amount of dollars with its cents: "5.00" for 5, and every digit of
/// a smaller amount.
fn dollars(amount: &corvid_decimal::Decimal) -> String {
    let text = amount.to_string();
    let (whole, cents) = text.split_once('.').unwrap_or((&text, ""));
    format!("{whole}.{cents:0<2}")
}

/// How long ago something was asked: "just now" under a minute, which
/// read "0 seconds ago" before, then "2 minutes ago", "3 hours ago".
fn ago(ms: u64) -> String {
    if ms < 60_000 {
        "just now".to_string()
    } else {
        format!("{} ago", span(ms))
    }
}

/// The page listing `waiting` for `reader`. `csrf` is the token the
/// forms carry; without one they are left out, since a post without it
/// would be refused.
pub fn list_page(waiting: &[Waiting], reader: &str, csrf: Option<&str>, now_ms: u64) -> String {
    let mut body = String::new();
    if waiting.is_empty() {
        body.push_str("<p>Nothing is waiting for approval.</p>");
    }
    for request in waiting {
        let mut labels = vec![format!("risk: {}", escape(&request.risk)), format!("data: {}", escape(&request.data))];
        // An action that spends nothing declares `$0.0`. Beside a refund it
        // read as a refund of nothing, so no limit is named then.
        if !request.max_cost.is_zero() {
            labels.push(format!("cost limit: ${}", dollars(&request.max_cost)));
        }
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
            "asked by {} {}; {}",
            escape(&request.requester),
            ago(now_ms.saturating_sub(request.created_ms)),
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
    crate::page_look::built_in_page("Approvals", &format!("<h1>Approvals</h1><p>Signed in as {reader}.</p>{body}", reader = escape(reader)))
}

/// The page a browser is shown after its Approve or Deny form: what
/// happened, in the endpoint's own words (`json`, the endpoint's answer
/// with status `status`), and a link back to the list. `decided` is the
/// heading for a decision that went through; `reason` is the status's
/// own words, said when the answer says nothing.
pub fn decision_page(success: bool, reason: &str, json: &serde_json::Value, decided: &str) -> String {
    let text = |key: &str| match json.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    // A request to a route that answers a page returned a document. It is
    // shown as the page it is, in a frame that can run nothing and reach
    // nothing of the reviewer's, and never as its markup.
    if success && text("result_kind") == "page" {
        let heading = if text("status") == "not_needed" { "No approval was needed".to_string() } else { decided.to_string() };
        // A page returned with a refusal (`return status 422 <page>`) says
        // so: the request ran, and the application refused it.
        let answered_with = match json.get("result_status").and_then(serde_json::Value::as_u64) {
            Some(status) => format!("It refused the request with status {status} and this page:"),
            None => "It answered with this page:".to_string(),
        };
        let said = if text("status") == "not_needed" { format!("{}. {answered_with}", text("detail")) } else { format!("The request ran. {answered_with}") };
        let mut answered = text("result");
        crate::page_look::with_look(&mut answered);
        return crate::page_look::built_in_page(
            &heading,
            &format!(
                "<h1>{h}</h1><p>{d}</p><iframe sandbox title=\"What the request answered\" srcdoc=\"{page}\" style=\"border:1px solid rgba(128,128,128,.3);border-radius:12px;height:28rem;width:100%\"></iframe><p><a href=\"/__approvals\">Back to approvals</a></p>",
                h = escape(&heading),
                d = escape(&said),
                page = escape(&answered),
            ),
        );
    }
    let gave_back = GaveBack::of(&json["result"]);
    let (heading, detail) = if success && text("status") == "not_needed" {
        // The request ran without reaching what was to be approved.
        ("No approval was needed".to_string(), format!("{}. {}", text("detail"), gave_back.sentence()).trim_end().to_string())
    } else if success && json.get("next_approval").is_some() {
        // A step of a request with several approvals: approved, and the
        // request now waits for its next step, listed on this page.
        (decided.to_string(), text("detail"))
    } else if success {
        // Approved, and what the request then did: a request that returned
        // an error did not do what was approved.
        let said = match &gave_back {
            GaveBack::Nothing => String::new(),
            GaveBack::Value(said) => said.clone(),
            GaveBack::Error(_) => format!("The request ran. {}", gave_back.sentence()),
        };
        (decided.to_string(), said)
    } else {
        let said = [text("detail"), text("error")].into_iter().find(|said| !said.is_empty());
        ("This was not decided".to_string(), said.unwrap_or_else(|| reason.to_string()))
    };
    crate::page_look::built_in_page(&heading, &format!("<h1>{h}</h1><p>{d}</p><p><a href=\"/__approvals\">Back to approvals</a></p>", h = escape(&heading), d = escape(&detail)))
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
            max_cost: corvid_decimal::Decimal::ZERO,
            irreversible: true,
            own,
            asked_again: 0,
        }
    }

    #[test]
    fn a_request_asked_again_says_so_and_that_it_runs_once() {
        let asked = Waiting { asked_again: 2, ..waiting(false) };
        let html = list_page(&[asked], "mo", Some("token"), 1_000_000);
        assert!(html.contains("asked again 2 times; it runs once"), "{html}");
        let once = list_page(&[waiting(false)], "mo", Some("token"), 1_000_000);
        assert!(!once.contains("asked again"), "{once}");
    }

    #[test]
    fn a_call_is_written_as_the_source_wrote_it() {
        assert_eq!(call_text("CloseAsRefunded", &[serde_json::json!(7), serde_json::json!("charged twice")]), "CloseAsRefunded(7, \"charged twice\")");
        assert_eq!(call_text("Publish", &[]), "Publish()");
    }

    /// A request asked a moment ago reads "just now", not "0 seconds ago".
    #[test]
    fn a_request_asked_a_moment_ago_reads_just_now() {
        let html = list_page(&[waiting(false)], "mo", Some("token"), 1_000_000 + 4_000);
        assert!(html.contains("asked by hana just now; expires in 14 minutes"), "{html}");
        assert!(!html.contains("seconds ago"), "{html}");
        assert_eq!([ago(0), ago(59_999), ago(60_000), ago(7_200_000)], ["just now", "just now", "1 minute ago", "2 hours ago"]);
    }

    /// A record argument is listed as its fields by label, and a secret's
    /// place as hidden: it read as JSON before.
    #[test]
    fn a_record_argument_is_listed_in_words_and_a_secret_is_hidden() {
        let asked = Waiting {
            action: "Refund".into(),
            arguments: vec![serde_json::json!({"reason": "charged twice", "card": crate::REDACTED_SECRET})],
            ..waiting(false)
        };
        let html = list_page(&[asked], "mo", Some("token"), 1_000_000);
        assert!(html.contains("Refund((Card: hidden, Reason: &quot;charged twice&quot;))"), "{html}");
        assert!(!html.contains("{&quot;") && !html.contains("&lt;redacted&gt;"), "{html}");
    }

    #[test]
    fn a_span_reads_in_its_largest_unit() {
        assert_eq!([span(0), span(1_000), span(59_999)], ["0 seconds", "1 second", "59 seconds"]);
        assert_eq!([span(60_000), span(900_000), span(3_600_000), span(172_800_000)], ["1 minute", "15 minutes", "1 hour", "2 days"]);
    }

    #[test]
    fn the_page_shows_what_is_asked_and_lets_a_reviewer_decide() {
        let html = list_page(&[waiting(false)], "mo", Some("tok\"en"), 1_000_000 + 120_000);
        // What is asked, escaped, with who asked and the times.
        assert!(html.contains("CloseAsRefunded(7, &quot;charged &lt;twice&gt;&quot;)"), "{html}");
        assert!(html.contains("asked by hana 2 minutes ago; expires in 13 minutes"), "{html}");
        assert!(html.contains("risk: refund · data: ticket · cannot be undone"), "{html}");
        assert!(!html.contains('$'), "a limit of nothing is not named beside the refund: {html}");
        for (limit, shown) in [("5", "$5.00"), ("2500.0", "$2500.00"), ("0.125", "$0.125")] {
            let asked = Waiting { max_cost: corvid_decimal::Decimal::parse(limit).unwrap(), ..waiting(false) };
            let html = list_page(&[asked], "mo", Some("token"), 1_000_000);
            assert!(html.contains(&format!("data: ticket · cost limit: {shown} · cannot be undone")), "{html}");
        }
        // Two forms, each carrying the token in the reserved field.
        assert!(html.contains("action=\"/__approvals/serve-1/approve\"") && html.contains("action=\"/__approvals/serve-1/deny\""), "{html}");
        assert_eq!(html.matches("name=\"corvid_csrf\" value=\"tok&quot;en\"").count(), 2, "{html}");
    }

    #[test]
    fn a_request_of_ones_own_and_a_reader_with_no_token_get_no_buttons() {
        let own = list_page(&[waiting(true)], "hana", Some("token"), 1_000_000);
        assert!(own.contains("You asked for this; someone else must decide.") && !own.contains("<form"), "{own}");
        let no_token = list_page(&[waiting(false)], "mo", None, 1_000_000);
        assert!(!no_token.contains("<form"), "{no_token}");
        let empty = list_page(&[], "mo", Some("token"), 0);
        assert!(empty.contains("Nothing is waiting for approval."), "{empty}");
        // A request past its time says so.
        let late = list_page(&[waiting(false)], "mo", Some("token"), 9_000_000);
        assert!(late.contains("; expired"), "{late}");
    }

    #[test]
    fn the_decision_page_says_what_the_endpoint_said() {
        for (result, said) in [
            (serde_json::json!({"tag": "ok", "ok": "Rucksack was given back"}), "<p>Rucksack was given back</p>"),
            (serde_json::json!({"tag": "err", "err": "Item 3 was already given back"}), "<p>The request ran. It returned an error: Item 3 was already given back</p>"),
        ] {
            let html = decision_page(true, "OK", &serde_json::json!({"status": "approved", "result": result}), "Approved");
            assert!(html.contains("<h1>Approved</h1>") && html.contains(said), "{html}");
        }
        let html = decision_page(true, "OK", &serde_json::json!({"status": "approved", "result": "Ticket 7 refunded"}), "Approved");
        assert!(html.contains("<h1>Approved</h1>") && html.contains("Ticket 7 refunded") && html.contains("href=\"/__approvals\""), "{html}");
        // The server's own pages say they are English, for a screen reader.
        assert!(html.starts_with("<!doctype html><html lang=\"en\">"), "{html}");
        let list = list_page(&[waiting(false)], "mo", None, 1_000_000);
        assert!(list.starts_with("<!doctype html><html lang=\"en\">"), "{list}");
        // And their viewport, so a reviewer's phone draws them at its own
        // width (readiness item 705).
        let framed = decision_page(true, "OK", &serde_json::json!({"status": "approved", "result": "<h1>Done</h1>", "result_kind": "page"}), "Approved");
        for page in [&html, &list, &framed] {
            assert!(page.contains("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"), "{page}");
        }

        // A request that answered a page is shown as that page, framed,
        // not as its markup in a paragraph.
        let document = "<!doctype html><html><head><title>Refunded</title></head><body><main><h1>Refunded</h1><p>Ticket 7 & its \"note\"</p></main></body></html>";
        let html = decision_page(true, "OK", &serde_json::json!({"status": "approved", "result": document, "result_kind": "page"}), "Approved");
        assert!(html.contains("<h1>Approved</h1>") && html.contains("It answered with this page:"), "{html}");
        assert!(html.contains("<iframe sandbox title=\"What the request answered\" srcdoc=\"&lt;!doctype html&gt;"), "{html}");
        assert!(html.contains("Ticket 7 &amp;amp; its &amp;quot;note&amp;quot;") || html.contains("Ticket 7 &amp; its &quot;note&quot;"), "the document is carried whole in the attribute: {html}");
        assert!(!html.contains("<p>&lt;!doctype"), "the markup is not printed as a paragraph: {html}");
        assert!(html.contains("href=\"/__approvals\""), "{html}");

        let html = decision_page(false, "Forbidden", &serde_json::json!({"error": "reviewer lacks the approval's required role"}), "Approved");
        assert!(html.contains("This was not decided") && html.contains("reviewer lacks the approval's required role"), "{html}");

        // A step of a request with two approvals says what it waits for next.
        let said = "Approved `First(4)`. The request now asks for `Second(4)`, which waits for a reviewer.";
        let html = decision_page(true, "Accepted", &serde_json::json!({"status": "approved", "detail": said, "next_approval": {"action": "Second"}}), "Approved");
        assert!(html.contains("<h1>Approved</h1>") && html.contains("The request now asks for `Second(4)`, which waits for a reviewer."), "{html}");
    }
}
