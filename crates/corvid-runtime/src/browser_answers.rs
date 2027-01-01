//! What a person's browser is answered when a request did not simply
//! succeed (docs/proposals/failure-pages-in-a-built-server.md).
//!
//! A program's routes and actions answer data. A browser showing that data
//! to a person would show raw JSON, so a request that asks for a page
//! (`text/html` in `Accept`) gets:
//! - a route's failure as a small page with the same status and the same
//!   words, and a link back ([`failure_page`]);
//! - where to sign in, when nobody is signed in ([`sign_in`]);
//! - for a form posted to an action, a redirect back to the page it came
//!   from when the action ran, and a page when it did not ([`action_form`]).
//!
//! Every Corvid server answers from here. This takes what a server knows
//! of the request as plain text and gives back a status, a `Location` or a
//! page; reading headers and building the response is the server's part.
//!
//! The way back is only ever a path on this server's own origin
//! ([`back_path`]), so an answer can never send a browser elsewhere.

use crate::route_policy::PolicyRefusal;
use reqwest::Url;

/// A browser's answer: a status, and a redirect or a page.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrowserAnswer {
    pub status: u16,
    pub location: Option<String>,
    pub page: Option<String>,
}

/// True when the request lists `text/html` in `Accept`: a person's browser
/// loading a page or submitting a form. `*/*`, which `fetch` and
/// command-line clients send, does not count.
pub fn accepts_page(accept: Option<&str>) -> bool {
    accept.is_some_and(|accept| accept.split(',').any(|part| part.trim().starts_with("text/html")))
}

/// True when the body is a form a browser posts.
pub fn is_form(content_type: Option<&str>) -> bool {
    media_type_is(content_type, "application/x-www-form-urlencoded")
}

/// True when an answer's body is JSON.
pub fn is_json(content_type: Option<&str>) -> bool {
    media_type_is(content_type, "application/json")
}

fn media_type_is(content_type: Option<&str>, wanted: &str) -> bool {
    content_type.and_then(|value| value.split(';').next()).is_some_and(|media| media.trim().eq_ignore_ascii_case(wanted))
}

/// The words a status is known by, such as `Not Found`.
fn reason(status: u16) -> Option<&'static str> {
    http::StatusCode::from_u16(status).ok().and_then(|status| status.canonical_reason())
}

/// What a `{error, detail}` failure says to a person: its detail, or its
/// error code when it has no detail, or the status's own words.
pub fn refusal_detail(json: &serde_json::Value, status: u16) -> String {
    let text = |key: &str| json.get(key).and_then(|v| v.as_str()).unwrap_or("");
    match (text("error"), text("detail")) {
        ("", "") => reason(status).unwrap_or("refused").to_string(),
        (error, "") => error.to_string(),
        (_, detail) => detail.to_string(),
    }
}

/// A route's failure, `status` with the JSON body `json`, as the page a
/// browser is shown: the status's words, what the JSON said, and a link to
/// `back` when there is one ([`way_back`]).
///
/// A signed-in person without the authority the route needs is told so
/// in words, with a link to sign in as someone else (`ways`): "Forbidden"
/// and a way back to the same page left them nowhere to go.
pub fn failure_page(status: u16, json: &serde_json::Value, loading_a_page: bool, ways: &[String], back: Option<&str>, next: Option<&str>) -> String {
    let refused_as = |refusal: PolicyRefusal| status == refusal.status && json.get("error").and_then(|v| v.as_str()) == Some(refusal.message);
    if refused_as(PolicyRefusal::INSUFFICIENT_AUTHORITY) {
        let heading = if loading_a_page { "You cannot open this page" } else { "You cannot do this" };
        let detail = "Your account does not have the permission this needs.";
        return page_with_steps(heading, detail, &sign_in_steps(ways, "Sign in as someone else", next), back);
    }
    if refused_as(PolicyRefusal::CSRF_FAILED) {
        return page_with_a_note(NOT_SENT, PAGE_TOO_OLD, &[], back, Some(crate::route_policy::CSRF_HOW_TO_SEND));
    }
    // A refused input is said from its entries, each field by its label:
    // `detail` names a field as a program does, in marks for code.
    let detail = if json.get("refused").is_some_and(|refused| refused.as_array().is_some_and(|entries| !entries.is_empty())) {
        refused_values_said(json).1
    } else if json.get("tag").and_then(|tag| tag.as_str()) == Some("err") {
        // A declared error the route returned (`crate::action_status`) says
        // what it says, never only the status's words.
        returned_error_detail(json)
    } else {
        refusal_detail(json, status)
    };
    page_with_steps(reason(status).unwrap_or("The request failed"), &detail, &[], back)
}

/// Where a failure page's "Back" leads: the page the request came from
/// ([`back_path`]), unless that page is a sign-in page, or is the page
/// that was just refused, which would answer the same again. Then it is
/// `/`, and nothing at all when `/` is the page refused.
pub fn way_back(asked: &Asked<'_>, public_base: Option<&str>) -> Option<String> {
    let without_query = |path: &str| path.split('?').next().unwrap_or(path).to_string();
    let refused = asked.path.filter(|_| asked.loading_a_page).map(without_query);
    let leads_back_here = |to: &str| {
        let to = without_query(to);
        to.starts_with("/auth/") || refused.as_deref() == Some(to.as_str())
    };
    let back = back_of(asked, public_base);
    if !leads_back_here(&back) {
        return Some(back);
    }
    (!leads_back_here("/")).then(|| "/".to_string())
}

/// The app's sign-in links for `providers`, by name in order: each is the
/// `/auth/<provider>/login` route the identity block serves.
pub fn sign_in_ways<'a>(providers: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut providers: Vec<&String> = providers.collect();
    providers.sort();
    providers.dedup();
    providers.into_iter().map(|provider| format!("/auth/{provider}/login")).collect()
}

/// What a browser with nobody signed in is given. Loading a page of an
/// app with one way to sign in goes straight there (`303`). Anything
/// else (a form that was posted, or several providers to choose from)
/// is a `401` page with a link for each way. `None` when the app has no
/// way to sign in, which leaves the plain failure page.
///
/// `next` is the page to return to once signed in: the page asked for, or
/// the page a form was posted from. Each way carries it as `?next=`, and
/// signing in keeps it (`sign_in::answers::remembering_return`).
pub fn sign_in(ways: &[String], loading_a_page: bool, next: Option<&str>) -> Option<BrowserAnswer> {
    let with_next = |way: &String| with_next(way, next);
    match ways {
        [] => None,
        [only] if loading_a_page => {
            let only = with_next(only);
            // A way that could not be a header's value is not offered.
            http::HeaderValue::from_str(&only).ok()?;
            Some(BrowserAnswer { status: 303, location: Some(only), page: None })
        }
        ways => {
            let links: String = ways
                .iter()
                .map(|way| {
                    let provider = way.trim_start_matches("/auth/").trim_end_matches("/login");
                    let label = if ways.len() == 1 { "Sign in".to_string() } else { format!("Sign in with {provider}") };
                    format!("<p><a href=\"{}\">{}</a></p>", escape(&with_next(way)), escape(&label))
                })
                .collect();
            let page = crate::page_look::built_in_page("Sign in", &format!("<h1>Sign in</h1><p>You need to sign in to do that.</p>{links}"));
            Some(BrowserAnswer { status: 401, location: None, page: Some(page) })
        }
    }
}

/// The one small page a browser is shown when something did not happen:
/// a heading a person reads, one sentence, the next steps a person can
/// take, each a link, and "Back" when there is somewhere to go back to.
/// `steps` are `(address, words)`.
fn page_with_steps(heading: &str, detail: &str, steps: &[(String, String)], back: Option<&str>) -> String {
    page_with_a_note(heading, detail, steps, back, None)
}

/// [`page_with_steps`], with `note` for the app's developer, folded away
/// under "For the app's developer" after what a person reads: a person
/// is told what to do, and a developer trying their own page in a browser
/// still learns why.
fn page_with_a_note(heading: &str, detail: &str, steps: &[(String, String)], back: Option<&str>, note: Option<&str>) -> String {
    let steps: String = steps.iter().map(|(to, words)| format!("<p><a href=\"{}\">{}</a></p>", escape(to), escape(words))).collect();
    let back = back.map(|to| format!("<p><a href=\"{}\">Back</a></p>", escape(to))).unwrap_or_default();
    let note = note.map(|note| format!("<details><summary>For the app's developer</summary><p>{}</p></details>", escape(note))).unwrap_or_default();
    crate::page_look::built_in_page(heading, &format!("<h1>{h}</h1><p>{d}</p>{steps}{back}{note}", h = escape(heading), d = escape(detail)))
}

/// The start of a refused field's `id`, followed by the field's name: what
/// the list of things to fix links to.
pub const REFUSED_FIELD_ID: &str = "corvid-field-";
/// The start of the `id` of the sentence under a refused field, which the
/// field is described by.
pub const REFUSED_SENTENCE_ID: &str = "corvid-refused-";

/// The attribute on a refused form's list of things to fix that holds, as
/// a JSON list, the page's heading for each number of things left to fix,
/// from none.
pub const REFUSED_HEADINGS: &str = "data-corvid-headings";

/// How many things there are to fix, in words up to ten: "one thing",
/// "two things", "12 things".
fn things(count: usize) -> String {
    const COUNTED: [&str; 10] = ["one thing", "two things", "three things", "four things", "five things", "six things", "seven things", "eight things", "nine things", "ten things"];
    COUNTED.get(count.wrapping_sub(1)).map_or_else(|| format!("{count} things"), |words| words.to_string())
}

/// The page a refused form comes back on
/// (docs/proposals/a-refused-form-comes-back.md, slice 2): a heading that
/// says how many things to fix, a list that names each one and links to
/// its field, the form `form` again holding what was sent, and Back. The
/// list carries the heading's words for every smaller count
/// ([`REFUSED_HEADINGS`]), for the page script to show as each refused
/// field is corrected.
/// `refused` is `(field, words)`, the words being the field's label and
/// its sentence as the refusal's entry gives them
/// ([`crate::refused_form::RefusedField::listed`]); the form marks each
/// field itself. An empty `field` is a refusal the form draws no field
/// for: its words are listed with no link.
pub fn refused_form_page(action: &str, form: &str, refused: &[(String, String)], back: &str) -> String {
    use crate::readable_label::readable_label;
    let name = readable_label(action);
    // The heading for every count the page may come to as its fields are
    // corrected, from none left to all: the page script chooses among them
    // (`page_forms/refusals-clear.js`) and words nothing itself.
    let headings: Vec<String> = (0..=refused.len()).map(|left| if left == 0 { name.clone() } else { format!("{name}: {} to fix", things(left)) }).collect();
    let heading = headings[refused.len()].clone();
    let headings = serde_json::to_string(&headings).unwrap_or_default();
    let items: String = refused
        .iter()
        .map(|(field, words)| match field.as_str() {
            "" => format!("<li>{}</li>", escape(words)),
            field => format!("<li><a href=\"#{REFUSED_FIELD_ID}{}\">{}</a></li>", escape(field), escape(words)),
        })
        .collect();
    crate::page_look::built_in_page(
        &heading,
        &format!("<h1>{h}</h1><ul {REFUSED_HEADINGS}=\"{all}\">{items}</ul>{form}<p><a href=\"{b}\">Back</a></p>", all = escape(&headings), h = escape(&heading), b = escape(back)),
    )
}

/// What a refused input's answer says to a person on a page that draws
/// no form: how many values were refused, and each one as its entry says
/// it, the field's label and then its sentence ("Value eur: Write a
/// number between 1 and 2000."), from the JSON alone, so both servers say
/// the same. No sentence is taken apart: the label and the sentence are
/// keys of the entry.
///
/// An answer that lists no value (the whole request was refused) says
/// its `detail`, without a position in the source.
pub fn refused_values_said(json: &serde_json::Value) -> (usize, String) {
    let refused = crate::refused_form::refused_fields(json);
    if !refused.is_empty() {
        let said: Vec<String> = refused.iter().map(crate::refused_form::RefusedField::listed).collect();
        return (refused.len(), said.join(" "));
    }
    let detail = crate::source_position::without_position(json.get("detail").and_then(|v| v.as_str()).unwrap_or(""));
    (1, if detail.is_empty() { "A value was refused.".to_string() } else { detail.to_string() })
}

/// What a page about an action is told beyond the action's answer, from
/// what the program declares and who is asking. Every word such a page
/// shows comes from the answer's JSON and from these.
#[derive(Debug, Clone, Copy, Default)]
pub struct ActionFacts<'a> {
    /// The permissions the action names in `requires`. They are in the
    /// program's published contract already; the roles that grant them
    /// are not, and are never shown.
    pub permissions: &'a [String],
    /// The ways to sign in ([`sign_in_ways`]).
    pub ways: &'a [String],
}

/// Where a person who may decide approvals reads and decides them.
const APPROVALS_PAGE: &str = "/__approvals";

/// The heading and sentence for a form refused for want of the session's
/// CSRF token. The page script puts the token in every form it draws, so a
/// person meets this only when the page was opened before they signed in
/// again, was left open past their session, or its script did not run.
/// What a program is told (`route_policy::CSRF_HOW_TO_SEND`) is about
/// headers and cookies, which a person can do nothing with.
const NOT_SENT: &str = "This was not sent";
const PAGE_TOO_OLD: &str = "The page was out of date, so nothing was changed. Go back, reload the page, and try again.";

/// The links that sign a person in, worded `one` when there is one way
/// and by provider when there are several.
fn sign_in_steps(ways: &[String], one: &str, next: Option<&str>) -> Vec<(String, String)> {
    ways.iter()
        .map(|way| {
            let provider = way.trim_start_matches("/auth/").trim_end_matches("/login");
            let words = if ways.len() == 1 { one.to_string() } else { format!("{one} with {provider}") };
            (with_next(way, next), words)
        })
        .collect()
}

/// A way to sign in, carrying the page to return to as `?next=` when it
/// is one a person may be returned to.
fn with_next(way: &str, next: Option<&str>) -> String {
    let Some(next) = next.and_then(crate::sign_in::answers::return_path) else { return way.to_string() };
    let mut address = Url::parse("http://sign-in.invalid").expect("a fixed address");
    address.set_path(way);
    address.query_pairs_mut().append_pair("next", next);
    format!("{}?{}", address.path(), address.query().unwrap_or_default())
}

/// The page to return to once signed in: the page a person loaded, or
/// the page a form was posted from.
pub fn return_after_sign_in(asked: &Asked<'_>, public_base: Option<&str>) -> Option<String> {
    if asked.loading_a_page {
        asked.path.map(str::to_string)
    } else {
        Some(back_of(asked, public_base))
    }
}

/// Public text for a declared error an action returned, as a form's
/// answer shows it, in words and never as the JSON a program reads.
///
/// Text is said as it is. A case of an error type is said by its name and
/// the text it holds (`BadPhone("too short")` is "Bad phone: too short"),
/// and a conflict by what happened to the row. A case's other values have
/// no names in the answer, so a number is not shown without one.
pub fn returned_error_detail(json: &serde_json::Value) -> String {
    let said = json.get("err").map(|error| in_words(error, Payload::TextOnly)).unwrap_or_default();
    if said.is_empty() {
        return "Return to the page to see its current state.".to_string();
    }
    said
}

/// What a request that ran gave back, for a person to read: the value it
/// returned in words, or the error it returned. An approval's pages showed
/// the JSON, `{"ok":"Given back","tag":"ok"}`, and a request that was
/// approved and then returned an error did not say that it had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GaveBack {
    /// Nothing to say: the request returned nothing.
    Nothing,
    Value(String),
    Error(String),
}

impl GaveBack {
    /// `result` is what the request returned, as its public JSON. A
    /// `Result` is read by its case; any other value is said as it is.
    pub fn of(result: &serde_json::Value) -> Self {
        let case = |name: &str| result.as_object().filter(|fields| fields.len() == 2 && result["tag"] == name).and_then(|fields| fields.get(name));
        if case("err").is_some() {
            return Self::Error(returned_error_detail(result));
        }
        let said = in_words(case("ok").unwrap_or(result), Payload::Everything);
        if said.is_empty() { Self::Nothing } else { Self::Value(said) }
    }

    /// The sentence that follows "it ran": empty when nothing came back.
    pub fn sentence(&self) -> String {
        match self {
            Self::Nothing => String::new(),
            Self::Value(said) => format!("It returned: {said}"),
            Self::Error(said) => format!("It returned an error: {said}"),
        }
    }
}

/// Which of a case's values are said. They have no names in the answer, so
/// an error, which is a sentence for a person, leaves out a number nothing
/// explains. A value that came back is the answer itself: all of it is
/// said.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Payload {
    TextOnly,
    Everything,
}

fn in_words(error: &serde_json::Value, payload: Payload) -> String {
    use serde_json::Value;
    let label = crate::readable_label::readable_label;
    match error {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(_) | Value::Number(_) => error.to_string(),
        Value::Array(several) => several.iter().map(|value| in_words(value, payload)).filter(|said| !said.is_empty()).collect::<Vec<_>>().join("; "),
        Value::Object(fields) if error["tag"] == "variant" => {
            let case = error["variant"].as_str().unwrap_or_default();
            match (error["type"].as_str(), case) {
                (Some("Conflict"), "Changed") => return "Someone changed it first. Go back to see how it is now.".to_string(),
                (Some("Conflict"), "Deleted") => return "It is no longer there.".to_string(),
                (Some("Conflict"), "Taken") => return "That is already taken.".to_string(),
                _ => {}
            }
            let texts: Vec<String> = fields
                .get("fields")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|value| payload == Payload::Everything || value.is_string())
                .map(|value| in_words(value, payload))
                .filter(|said| !said.is_empty())
                .collect();
            if texts.is_empty() { format!("{}.", label(case)) } else { format!("{}: {}", label(case), texts.join("; ")) }
        }
        Value::Object(fields) => fields
            .iter()
            .map(|(key, value)| (key, in_words(value, payload)))
            .filter(|(_, said)| !said.is_empty())
            .map(|(key, said)| format!("{}: {said}", label(key)))
            .collect::<Vec<_>>()
            .join("; "),
    }
}

/// The attribute on the page that says an action ran and returned its
/// error. The forms script reads it, not the status, which may be any a
/// case of the error names (`@status(404)`).
pub const RETURNED_ERROR_MARK: &str = "data-corvid-returned-error";

/// The fragment on the address a form that was sent and accepted returns
/// to (docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md).
/// It says one thing, that the send succeeded, and only the server says
/// it. The page script (`page_forms/sent-notice.js`) reads it together
/// with what the tab kept when the form was submitted, says "done" in the
/// page's live region, and takes it off the address. A fragment is never
/// sent to a server, so it reaches no log, and it holds nothing a person
/// typed.
pub const SENT_MARK: &str = "#corvid-done";

/// What a browser's form posted to `action` is answered: the action
/// answered `status` with the JSON body `json`, and `returned_error` says
/// whether that answer is a declared error it returned. A run that
/// succeeded goes back to the page it came from (`303`); anything else is
/// a page saying what happened, with the status the action answered. The
/// way back carries [`SENT_MARK`], so the page it loads says the form was
/// sent.
///
/// `json` is read only when a page is shown, so a server may pass a
/// closure that reads the body only then.
///
/// Every page is a heading a person reads, one sentence, and the next
/// step as a link (docs/proposals/a-refused-form-comes-back.md). The
/// action is named as its form labels it: `add_item` is "Add item".
pub fn action_form(status: u16, json: impl FnOnce() -> serde_json::Value, returned_error: bool, action: &str, back: String, facts: &ActionFacts<'_>) -> BrowserAnswer {
    let succeeded = (200..300).contains(&status);
    if succeeded && status != 202 && !returned_error {
        return BrowserAnswer { status: 303, location: Some(format!("{back}{SENT_MARK}")), page: None };
    }
    let json = json();
    let text = |key: &str| json.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let name = crate::readable_label::readable_label(action);
    let mut steps: Vec<(String, String)> = Vec::new();
    let (heading, detail) = if returned_error {
        // Marked, so the forms script reads it as the action's own answer
        // whatever status its error's case names, never as the server's
        // refusal (`RETURNED_ERROR_MARK`).
        let page = page_with_steps(&format!("{name} returned an error"), &returned_error_detail(&json), &[], Some(&back))
            .replacen("<main>", &format!("<main {RETURNED_ERROR_MARK}>"), 1);
        return BrowserAnswer { status, location: None, page: Some(page) };
    } else if status == 202 {
        return sent_for_approval(&json, &name, back);
    } else if status == 401 {
        steps = sign_in_steps(facts.ways, "Sign in", Some(&back));
        ("Sign in to continue".to_string(), format!("{name} needs you to be signed in."))
    } else if status == 403 && text("error") == PolicyRefusal::INSUFFICIENT_AUTHORITY.message {
        steps = sign_in_steps(facts.ways, "Sign in as someone else", Some(&back));
        // A permission is named as the program declares it, without the
        // marks code is written in, which a person would read as part of it.
        let needs = match facts.permissions {
            [] => "a permission your account does not have".to_string(),
            [one] => format!("the permission {one}, which your account does not have"),
            several => format!("the permissions {}, and your account does not have them all", several.join(", ")),
        };
        ("You cannot do this".to_string(), format!("{name} needs {needs}."))
    } else if status == PolicyRefusal::CSRF_FAILED.status && text("error") == PolicyRefusal::CSRF_FAILED.message {
        let page = page_with_a_note(NOT_SENT, PAGE_TOO_OLD, &[], Some(&back), Some(crate::route_policy::CSRF_HOW_TO_SEND));
        return BrowserAnswer { status, location: None, page: Some(page) };
    } else if status == 400 {
        let (count, said) = refused_values_said(&json);
        (format!("{name}: {} to fix", things(count)), said)
    } else {
        (format!("{name} did not run"), crate::source_position::without_position(&refusal_detail(&json, status)).to_string())
    };
    BrowserAnswer { status, location: None, page: Some(page_with_steps(&heading, &detail, &steps, Some(&back))) }
}

/// The `202` page a browser's form is shown when what it posted waits for
/// approval, whether an action or a route took it: **Sent for approval**,
/// that `name` (in words) waits, and **See where it stands** leading to
/// the receipt's `poll` address.
fn sent_for_approval(json: &serde_json::Value, name: &str, back: String) -> BrowserAnswer {
    let mut steps = Vec::new();
    // The address the answer gives to read how it ends, when it is a path
    // of this server.
    let poll = json.get("poll").and_then(serde_json::Value::as_str).unwrap_or("");
    if poll.starts_with('/') && !poll.starts_with("//") {
        steps.push((poll.to_string(), "See where it stands".to_string()));
    }
    // No way to the approvals page: the page goes to the person who made
    // the request, and nobody decides their own approval
    // (`approval_reviewer::reviewer_of`, separation of duties).
    let page = page_with_steps("Sent for approval", &format!("{name} is waiting for someone to approve it."), &steps, Some(&back));
    BrowserAnswer { status: 202, location: None, page: Some(page) }
}

/// True when `json` is the receipt a request is answered with when its
/// approval was queued ([`crate::approval_answers::queued`]): its `poll` is
/// the address of its `approval_id`. A route's own `202` that is not one
/// is the program's answer and is sent as it is.
fn is_approval_receipt(json: &serde_json::Value) -> bool {
    let text = |key: &str| json.get(key).and_then(serde_json::Value::as_str);
    text("approval_id").is_some_and(|id| text("poll") == Some(crate::approval_answers::poll_address(id).as_str()))
}

/// The heading and the sentence for a request, called `asked`, that ran
/// without needing its approval: it is done, and is not to be sent again.
fn not_needed(asked: &str) -> (String, String) {
    ("Done".to_string(), format!("{asked} has run. It turned out not to need approval, so there is no need to send it again."))
}

/// What a browser's form posted to a route is answered when the route
/// answered `status` with `json`: the page an action's form is shown
/// ([`action_form`]) when the request waits for approval, and `None`
/// otherwise. `name` is what the form is called, in words
/// ([`crate::refused_form::route_form_name`]).
pub fn route_form(status: u16, json: &serde_json::Value, name: &str, back: String) -> Option<BrowserAnswer> {
    (status == 202 && is_approval_receipt(json)).then(|| sent_for_approval(json, name, back))
}

/// The page a person reads at an approval's address
/// ([`crate::approval_answers::poll_address`]): where their request
/// stands, in words, from what a reader of the approval is given as JSON
/// (`view`): `action`, `status`, and once it ran, what it returned. The
/// "See where it stands" link on [`action_form`]'s page leads here; it led
/// to the JSON. `may_decide` adds the way to the approvals page.
pub fn approval_page(view: &serde_json::Value, may_decide: bool) -> String {
    let text = |key: &str| match view.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    let asked = crate::readable_label::readable_label(&text("action"));
    let (heading, mut detail) = match text("status").as_str() {
        "pending" => ("Waiting for approval".to_string(), format!("{asked} is waiting for someone to approve it. Reload this page to see whether it has been decided.")),
        "approved" => ("Approved".to_string(), format!("{asked} was approved and has run.")),
        // The request ran to its end without reaching its `approve`:
        // nobody approved it and nobody denied it.
        crate::approval_queue::NOT_NEEDED => not_needed(&asked),
        // A denied request may still have run: one a server stopped
        // deciding may have, and one closed as not needed by a release
        // that had no status for it did. The view says which
        // (`WhetherItRan`).
        "denied" => match text("ran").as_str() {
            "yes" => not_needed(&asked),
            "unknown" => (
                "Not known whether it ran".to_string(),
                format!("The server stopped while {asked} was being decided, so it may have run. Check whether it did before you send it again."),
            ),
            _ => ("Not approved".to_string(), format!("{asked} was not approved, so it did not run.")),
        },
        "expired" => ("No longer waiting".to_string(), format!("Nobody decided {asked} in time, so it did not run. Send it again if it is still needed.")),
        other => (readable_label_of_status(other), format!("{asked}: {other}.")),
    };
    // A request with several approvals says which steps before the last
    // were approved, then where the last stands.
    if let Some(steps) = view.get("steps").and_then(serde_json::Value::as_array).filter(|steps| steps.len() > 1) {
        let approved: String = steps[..steps.len() - 1]
            .iter()
            .filter(|step| step.get("status").and_then(serde_json::Value::as_str) == Some("approved"))
            .filter_map(|step| step.get("action").and_then(serde_json::Value::as_str))
            .map(|action| format!("{} was approved. ", crate::readable_label::readable_label(action)))
            .collect();
        detail = format!("{approved}{detail}");
    }
    // What it returned, when the server kept it for this reader. A page a
    // route answered is not shown here: it is the program's markup.
    let gave_back = if text("result_kind") == "page" { GaveBack::Nothing } else { GaveBack::of(&view["result"]) };
    if gave_back != GaveBack::Nothing {
        detail.push_str(&format!(" {}", gave_back.sentence()));
    } else if view.get("result_too_large").is_some() {
        detail.push_str(" What it returned was too large to keep.");
    }
    let mut steps = Vec::new();
    if may_decide {
        steps.push((APPROVALS_PAGE.to_string(), "Open approvals".to_string()));
    }
    page_with_steps(&heading, &detail, &steps, Some("/"))
}

/// A status the approval page has no sentence for, as a heading.
fn readable_label_of_status(status: &str) -> String {
    if status.is_empty() { "Where it stands".to_string() } else { crate::readable_label::readable_label(status) }
}

/// What a server knows of the request it is answering, as plain text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked<'a> {
    /// Whether the request loads a page (`GET`) and does not post one.
    pub loading_a_page: bool,
    pub accept: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub referer: Option<&'a str>,
    pub host: Option<&'a str>,
    /// The path the request asked for.
    pub path: Option<&'a str>,
    /// The form the request posted, as it was sent, when it posted one.
    pub posted: Option<&'a str>,
}

/// The answer a server was about to send.
#[derive(Debug, Clone, Copy)]
pub struct Answered<'a> {
    pub status: u16,
    pub content_type: Option<&'a str>,
    pub body: &'a str,
    /// The action the request called, when it called one, and whether the
    /// answer is a declared error the action returned.
    pub action: Option<(&'a str, bool)>,
    /// The permissions that action names in `requires`, for the page a
    /// signed-in person without them is shown.
    pub permissions: &'a [String],
    /// What the form is called, in words, when a route that reads a form
    /// answered ([`crate::refused_form::route_form_name`]).
    pub route_form: Option<&'a str>,
}

/// The answer a browser gets in place of `answered`, or `None` to send
/// `answered` as it is. A request that did not ask for a page is never
/// changed. A form posted to an action gets [`action_form`]'s answer, and
/// one posted to a route that waits for approval [`route_form`]'s.
/// Any other failure whose body is JSON becomes [`failure_page`], or
/// [`sign_in`]'s answer when nobody is signed in and `ways` has a way.
///
/// `corvid serve` makes these same calls in this order from its own
/// adapter (`serve_cmd/browser_form.rs`), which reads an answer's body
/// only once it knows a page will show it. The two are held equal by
/// `a_browser_is_answered_alike_by_both_servers` in
/// `crates/corvid-cli/tests/native_routes.rs`.
pub fn for_browser(asked: &Asked<'_>, answered: &Answered<'_>, ways: &[String], public_base: Option<&str>) -> Option<BrowserAnswer> {
    if !accepts_page(asked.accept) {
        return None;
    }
    let back = || back_of(asked, public_base);
    let json = || serde_json::from_str(answered.body).unwrap_or(serde_json::Value::Null);
    if let Some((action, returned_error)) = answered.action {
        if is_form(asked.content_type) {
            let facts = ActionFacts { permissions: answered.permissions, ways };
            return Some(action_form(answered.status, json, returned_error, action, back(), &facts));
        }
    }
    if let Some(name) = answered.route_form.filter(|_| answered.status == 202 && is_form(asked.content_type) && is_json(answered.content_type)) {
        return route_form(answered.status, &json(), name, back());
    }
    if !(400..600).contains(&answered.status) || !is_json(answered.content_type) {
        return None;
    }
    let next = return_after_sign_in(asked, public_base);
    if answered.status == 401 {
        if let Some(answer) = sign_in(ways, asked.loading_a_page, next.as_deref()) {
            return Some(answer);
        }
    }
    let page = failure_page(answered.status, &json(), asked.loading_a_page, ways, way_back(asked, public_base).as_deref(), next.as_deref());
    Some(BrowserAnswer { status: answered.status, location: None, page: Some(page) })
}

/// The page a request came from, as a path of this server: where a form
/// that was accepted returns to, and where "Back" leads.
///
/// It is the page `Referer` names ([`back_path`]), with one exception. A
/// form drawn again after a refusal is drawn at the address it posts to
/// (`/actions/add_item`), so when it is corrected and sent, `Referer`
/// names that address, which is no page: a person who corrected a form was
/// sent "back" to it and met `405 Method Not Allowed`. Such a form says
/// the page it first came from in a hidden field
/// ([`corvid_types::action_input::FORM_BACK_FIELD`]), and that page is the
/// way back.
///
/// The field is read only from a form posted from the very address it is
/// posted to, and only when it is a path of this server a person may be
/// returned to (`sign_in::answers::return_path`): never a host, and so
/// never another site. A form posted from an action's address that names
/// no such page goes to `/`.
pub fn back_of(asked: &Asked<'_>, public_base: Option<&str>) -> String {
    let back = back_path(asked.referer, asked.host, public_base);
    let without_query = |path: &str| path.split(['?', '#']).next().unwrap_or(path).to_string();
    let from_its_own_address = !asked.loading_a_page && asked.path.is_some_and(|path| without_query(path) == without_query(&back));
    if !from_its_own_address {
        return back;
    }
    let first_page = asked
        .posted
        .and_then(|posted| corvid_text::form_values(posted).ok())
        .and_then(|mut given| given.remove(corvid_types::action_input::FORM_BACK_FIELD))
        .and_then(|values| <[String; 1]>::try_from(values).ok())
        .and_then(|[value]| crate::sign_in::answers::return_path(&value).map(str::to_string))
        // A path that could not be a header's value is not a way back.
        .filter(|path| http::HeaderValue::from_str(path).is_ok());
    // An action's address is never a page: a form that came from one and
    // says no page it may be returned to goes to `/`. A route's own
    // address may be the page its form is on (`GET` and `POST /books`).
    first_page.unwrap_or_else(|| if back.starts_with(corvid_types::action_input::ACTIONS_PATH) { "/".to_string() } else { back })
}

/// The server's own origin: the configured public base URL, or, without
/// one, the request's `Host` (refused when it carries credentials). The
/// one rule every check that compares a request's origin uses.
pub fn own_origin(host: Option<&str>, public_base: Option<&str>) -> Option<Url> {
    match public_base {
        Some(base) => Url::parse(base).ok(),
        None => host
            .and_then(|host| host.parse::<http::uri::Authority>().ok())
            .filter(|authority| !authority.as_str().contains('@'))
            .and_then(|authority| Url::parse(&format!("http://{authority}")).ok()),
    }
}

/// The path of the page the request came from, when `referer` has this
/// server's own origin; `/` otherwise. Only a path is ever returned, never
/// a host.
pub fn back_path(referer: Option<&str>, host: Option<&str>, public_base: Option<&str>) -> String {
    let own = own_origin(host, public_base);
    let referer = referer.and_then(|referer| Url::parse(referer).ok());
    let (Some(own), Some(referer)) = (own, referer) else { return "/".into() };
    if !matches!(referer.scheme(), "http" | "https") || referer.origin() != own.origin() {
        return "/".into();
    }
    let mut path = referer.path().to_string();
    if let Some(query) = referer.query() {
        path.push('?');
        path.push_str(query);
    }
    // A path that begins `//` would be read as another host.
    if !path.starts_with('/') || path.starts_with("//") {
        return "/".into();
    }
    path
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every page the server writes in its own words says they are
    /// English, so a screen reader reads them in the right voice. Before,
    /// none of them said, and a reader fell back to its own language.
    /// Each says its viewport too, so a phone draws it at its own width: a
    /// tester found none of them did (readiness items 234 and 705).
    #[test]
    fn every_page_the_server_writes_itself_says_its_language_and_its_viewport() {
        let ways = ["/auth/google/login".to_string(), "/auth/github/login".to_string()];
        let pages = [
            sign_in(&ways, false, None).and_then(|answer| answer.page).expect("a sign-in page"),
            page_with_steps("Not found", "Nothing is here.", &[], Some("/")),
            refused_form_page("Place", "<form></form>", &[("sku".to_string(), "Sku: Use the format SKU-123456".to_string())], "/"),
            approval_page(&serde_json::json!({"action": "write_off", "status": "pending"}), true),
            action_form(202, || serde_json::json!({"poll": "/__approvals/a-1"}), false, "write_off", "/".to_string(), &ActionFacts::default()).page.expect("a page"),
            action_form(409, || serde_json::json!({"tag": "err", "err": "Taken"}), true, "hold", "/".to_string(), &ActionFacts::default()).page.expect("a page"),
            failure_page(404, &serde_json::json!({"error": "not_found"}), true, &[], Some("/"), None),
        ];
        for page in pages {
            assert!(page.starts_with("<!doctype html><html lang=\"en\">"), "{page}");
            assert!(page.contains("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"), "{page}");
        }
    }

    /// The list at the top shows the words it is given for each field,
    /// which are the label and the sentence of the refusal's entry: the
    /// page adds no name of its own and rewrites nothing.
    #[test]
    fn a_refused_forms_page_counts_what_to_fix_and_links_to_each_field() {
        let one = vec![("due_date".to_string(), "When it is due: Fill this in.".to_string())];
        let page = refused_form_page("add_item", "<form></form>", &one, "/list");
        assert!(page.contains("<h1>Add item: one thing to fix</h1>"), "{page}");
        assert!(page.contains("<li><a href=\"#corvid-field-due_date\">When it is due: Fill this in.</a></li>"), "{page}");
        assert!(page.contains("<form></form><p><a href=\"/list\">Back</a></p>"), "{page}");
        let twelve: Vec<(String, String)> = (0..12).map(|n| (format!("f{n}"), "Fill this in.".to_string())).collect();
        assert!(refused_form_page("add_item", "", &twelve, "/").contains("<h1>Add item: 12 things to fix</h1>"));
        let two = vec![one[0].clone(), ("note".to_string(), "Note: <b>".to_string())];
        let page = refused_form_page("add_item", "", &two, "/");
        assert!(page.contains("two things to fix") && page.contains("Note: &lt;b&gt;"), "a sentence is escaped: {page}");
    }

    /// A refused field that is corrected in the browser loses its mark
    /// (readiness item 707), and the heading then counts what is left. The
    /// page script chooses the heading; the words are written here, one
    /// for each count from none left to all.
    #[test]
    fn a_refused_forms_heading_carries_the_words_for_every_smaller_count() {
        let two = vec![("name".to_string(), "Name: Fill this in.".to_string()), ("note".to_string(), "Note: Fill this in.".to_string())];
        let page = refused_form_page("add_item", "<form></form>", &two, "/");
        let all = r#"["Add item","Add item: one thing to fix","Add item: two things to fix"]"#.replace('"', "&quot;");
        assert!(page.contains(&format!("<h1>Add item: two things to fix</h1><ul {REFUSED_HEADINGS}=\"{all}\"><li>")), "{page}");
        assert!(page.contains("<title>Add item: two things to fix</title>"), "{page}");
    }

    /// A person corrected a refused form, it was accepted, and they were
    /// sent to `/actions/add_item`, which answers `405`: the form drawn
    /// again is at the address it posts to, so that address was `Referer`.
    /// The way back is the page the form says it first came from.
    #[test]
    fn a_form_corrected_after_a_refusal_goes_back_to_the_page_it_was_first_on() {
        let form = |referer: &'static str, posted: &'static str| Asked {
            accept: Some("text/html"),
            content_type: Some("application/x-www-form-urlencoded"),
            host: Some("app.test"),
            referer: Some(referer),
            path: Some("/actions/add_item"),
            posted: Some(posted),
            ..Asked::default()
        };
        // First sent from its page: the page `Referer` names.
        assert_eq!(back_of(&form("http://app.test/family?room=Hall", "name=Lamp"), None), "/family?room=Hall");
        // Sent again from the address it was drawn again at.
        let again = form("http://app.test/actions/add_item", "corvid_back=%2Ffamily%3Froom%3DHall&name=Lamp");
        assert_eq!(back_of(&again, None), "/family?room=Hall");
        let ran = Answered { status: 200, content_type: Some("application/json"), body: "{}", action: Some(("add_item", false)), permissions: &[], route_form: None };
        let answer = for_browser(&again, &ran, &[], None).expect("a redirect");
        assert_eq!((answer.status, answer.location.as_deref()), (303, Some("/family?room=Hall#corvid-done")));
        // The field is read only from a form posted from its own address: a
        // form on any other page cannot choose where its sender is sent.
        assert_eq!(back_of(&form("http://app.test/family", "corvid_back=%2Fadmin&name=Lamp"), None), "/family");
        // And only as a path of this server a person may be returned to.
        for elsewhere in ["https%3A%2F%2Fevil.test%2F", "%2F%2Fevil.test", "%2F%5Cevil.test", "family", "%2Fauth%2Fdev", "", "%2Fa%0D%0AX%3A1"] {
            let posted = format!("corvid_back={elsewhere}&name=Lamp");
            let asked = Asked { posted: Some(&posted), ..form("http://app.test/actions/add_item", "") };
            assert_eq!(back_of(&asked, None), "/", "{elsewhere}");
        }
        // Said twice, it is not read.
        assert_eq!(back_of(&form("http://app.test/actions/add_item", "corvid_back=%2Fa&corvid_back=%2Fb"), None), "/");
        // A route's form may be on the page at the address it posts to.
        let route = Asked { path: Some("/books"), ..form("http://app.test/books", "title=Dune") };
        assert_eq!(back_of(&route, None), "/books");
        // A form from another site has no way back but `/`.
        assert_eq!(back_of(&form("http://evil.test/actions/add_item", "corvid_back=%2Ffamily"), None), "/");
    }

    /// A form that was sent and accepted goes back to its page with the
    /// mark that lets the page say so (readiness item 707): before, the
    /// page loaded again with nothing said. Nothing but a success carries
    /// the mark.
    #[test]
    fn only_a_form_that_was_accepted_returns_with_the_mark_that_says_so() {
        let none = ActionFacts::default();
        let sent = action_form(200, || serde_json::Value::Null, false, "add_item", "/list?page=2".into(), &none);
        assert_eq!((sent.status, sent.location.as_deref(), sent.page), (303, Some("/list?page=2#corvid-done"), None));
        for (status, returned_error) in [(202, false), (400, false), (401, false), (403, false), (500, false), (200, true), (409, true)] {
            let answer = action_form(status, || serde_json::json!({"poll": "/__approvals/a"}), returned_error, "add_item", "/list".into(), &none);
            assert_eq!(answer.location, None, "{status}");
            assert!(answer.page.is_some_and(|page| !page.contains(SENT_MARK)), "{status}");
        }
    }

    #[test]
    fn several_ways_to_sign_in_are_offered_and_none_is_chosen() {
        let ways = ["/auth/github/login".to_string(), "/auth/google/login".to_string()];
        for loading_a_page in [true, false] {
            let answer = sign_in(&ways, loading_a_page, None).expect("a sign-in page");
            assert_eq!((answer.status, answer.location), (401, None));
        }
        // One way: loading a page goes there, a posted form is told where.
        let one = ["/auth/google/login".to_string()];
        let taken = sign_in(&one, true, None).expect("a redirect");
        assert_eq!((taken.status, taken.location.as_deref()), (303, Some("/auth/google/login")));
        assert_eq!(sign_in(&one, false, None).expect("a page").status, 401);
        // No identity provider at all: the plain failure page stays.
        assert!(sign_in(&[], true, None).is_none());
    }

    #[test]
    fn back_goes_only_to_this_servers_own_pages() {
        let back = |referer: &str| back_path(Some(referer), Some("app.example:8080"), None);
        assert_eq!(back("http://app.example:8080/board/7?tab=done#top"), "/board/7?tab=done");
        assert_eq!(back("https://app.example:8080"), "/");
        assert_eq!(back("https://evil.example/board"), "/", "another host is never a destination");
        assert_eq!(back("http://app.example:8080//evil.example/x"), "/", "a path read as a host is refused");
        assert_eq!(back("javascript:alert(1)"), "/");
        assert_eq!(back_path(None, Some("app.example:8080"), None), "/");
    }

    #[test]
    fn a_typed_error_is_visible_and_escaped_while_an_ordinary_record_redirects() {
        let body = serde_json::json!({ "tag": "err", "err": "Try <again>" });
        let none = ActionFacts::default();
        let ordinary = action_form(200, || body.clone(), false, "submit", "/app".into(), &none);
        assert_eq!((ordinary.status, ordinary.location.as_deref()), (303, Some("/app#corvid-done")));
        let error = action_form(200, || body.clone(), true, "submit", "/app".into(), &none);
        assert_eq!(error.status, 200);
        let html = error.page.expect("a page");
        assert!(html.contains("Try &lt;again&gt;"));
        assert!(html.contains("href=\"/app\""));
    }

    #[test]
    fn a_failure_page_says_what_the_json_said() {
        let page = failure_page(404, &serde_json::json!({ "error": "no_such_route", "detail": "nothing is served at <here>" }), true, &[], Some("/"), None);
        assert!(page.contains("<h1>Not Found</h1>") && page.contains("nothing is served at &lt;here&gt;"), "{page}");
        assert_eq!(refusal_detail(&serde_json::json!({ "error": "no_such_route" }), 404), "no_such_route");
        assert_eq!(refusal_detail(&serde_json::Value::Null, 404), "Not Found");
    }

    #[test]
    fn a_failure_page_for_a_returned_error_says_the_error() {
        let page = failure_page(422, &serde_json::json!({ "tag": "err", "err": "too much <for now>" }), true, &[], Some("/"), None);
        assert!(page.contains("<h1>Unprocessable Entity</h1>") && page.contains("too much &lt;for now&gt;"), "{page}");
    }

    /// The page for an error the action returned carries the mark the forms
    /// script reads, under a status its case named; a refusal's does not.
    #[test]
    fn a_returned_errors_page_carries_its_mark_whatever_its_status() {
        let facts = ActionFacts { permissions: &[], ways: &[] };
        let returned = action_form(503, || serde_json::json!({ "tag": "err", "err": { "tag": "variant", "variant": "BoardOffline" } }), true, "move_card", "/".into(), &facts);
        assert!(returned.page.as_deref().is_some_and(|page| page.contains(&format!("<main {RETURNED_ERROR_MARK}>"))), "{returned:?}");
        let refused = action_form(422, || serde_json::json!({ "error": "bad_input" }), false, "move_card", "/".into(), &facts);
        assert!(!refused.page.as_deref().unwrap_or_default().contains(RETURNED_ERROR_MARK), "{refused:?}");
    }

    #[test]
    fn only_a_request_listing_html_asked_for_a_page() {
        assert!(accepts_page(Some("text/html,application/xhtml+xml")));
        assert!(!accepts_page(Some("application/json")) && !accepts_page(Some("*/*")) && !accepts_page(None));
        assert!(is_form(Some("application/x-www-form-urlencoded; charset=utf-8")) && !is_form(Some("application/json")));
    }

    #[test]
    fn only_a_request_that_asked_for_a_page_is_answered_one() {
        let failed = Answered { status: 500, content_type: Some("application/json"), body: r#"{"error":"handler_failed","detail":"It <broke>."}"#, action: None, permissions: &[], route_form: None };
        let browser = Asked { accept: Some("text/html,*/*;q=0.8"), host: Some("app.test"), referer: Some("http://app.test/list?page=2"), ..Asked::default() };
        assert_eq!(for_browser(&Asked { accept: Some("*/*"), ..browser }, &failed, &[], None), None);
        let page = for_browser(&browser, &failed, &[], None).expect("a page");
        assert_eq!((page.status, &page.location), (500, &None));
        let html = page.page.expect("a page");
        assert!(html.contains("It &lt;broke&gt;.") && html.contains("href=\"/list?page=2\""), "{html}");
        // A success, and a failure that is not JSON, are sent as they are.
        assert_eq!(for_browser(&browser, &Answered { status: 200, ..failed }, &[], None), None);
        assert_eq!(for_browser(&browser, &Answered { content_type: Some("text/html; charset=utf-8"), ..failed }, &[], None), None);
    }

    #[test]
    fn nobody_signed_in_is_shown_where_to_sign_in() {
        let refused = Answered { status: 401, content_type: Some("application/json"), body: r#"{"error":"unauthenticated"}"#, action: None, permissions: &[], route_form: None };
        let loading = Asked { loading_a_page: true, accept: Some("text/html"), ..Asked::default() };
        let ways = ["/auth/google/login".to_string()];
        let there = for_browser(&loading, &refused, &ways, None).expect("a redirect");
        assert_eq!((there.status, there.location.as_deref()), (303, Some("/auth/google/login")));
        // An app with no way to sign in shows the plain failure.
        let plain = for_browser(&loading, &refused, &[], None).expect("a page");
        assert_eq!(plain.status, 401);
        assert!(plain.page.is_some_and(|page| page.contains("<h1>Unauthorized</h1>")));
    }

    /// A person is told a returned error in words, whatever its type: the
    /// JSON a program reads was once shown to them.
    #[test]
    fn what_an_approved_request_gave_back_is_said_in_words() {
        use serde_json::json;
        let page = |result: serde_json::Value| approval_page(&json!({"action": "GiveBack", "status": "approved", "ran": "yes", "result": result}), false);
        for (result, said) in [
            (json!({"tag": "ok", "ok": "Rucksack was given back"}), "has run. It returned: Rucksack was given back"),
            (json!({"tag": "err", "err": "Item 3 was already given back"}), "has run. It returned an error: Item 3 was already given back"),
            (json!({"tag": "err", "err": {"tag": "variant", "type": "GiveBackError", "variant": "AlreadyGone", "fields": []}}), "It returned an error: Already gone."),
            (json!({"id": 7, "customer_name": "Ana"}), "It returned: Customer name: Ana; Id: 7"),
            (json!("Ticket 7 refunded"), "It returned: Ticket 7 refunded"),
            // All that a case holds is the answer.
            (json!({"tag": "variant", "type": "Outcome", "variant": "Created", "fields": [42, {"paid": true}, [1, 2]]}), "It returned: Created: 42; Paid: true; 1; 2"),
            (json!({"tag": "ok", "ok": {"tag": "variant", "type": "Outcome", "variant": "NothingToDo", "fields": []}}), "It returned: Nothing to do."),
        ] {
            let page = page(result.clone());
            assert!(page.contains(said) && !page.contains("&quot;tag&quot;"), "{result}: {page}");
        }
        for nothing in [serde_json::Value::Null, json!({"tag": "ok", "ok": null})] {
            assert!(!page(nothing.clone()).contains("It returned"), "{nothing}");
        }
        // A record of the program's own that has a `tag` is a record.
        assert_eq!(GaveBack::of(&json!({"tag": "ok", "note": "x"})), GaveBack::Value("Note: x; Tag: ok".into()));
    }

    #[test]
    fn a_returned_error_is_said_in_words() {
        let said = |error: serde_json::Value| returned_error_detail(&serde_json::json!({ "tag": "err", "err": error }));
        let case = |of: &str, name: &str, fields: serde_json::Value| serde_json::json!({ "tag": "variant", "type": of, "variant": name, "fields": fields });
        assert_eq!(said("Too late".into()), "Too late");
        assert_eq!(said(case("SignupError", "NoSuchShift", serde_json::json!([]))), "No such shift.");
        assert_eq!(said(case("SignupError", "ShiftFull", serde_json::json!([2]))), "Shift full.");
        assert_eq!(said(case("SignupError", "BadPhone", serde_json::json!(["too short"]))), "Bad phone: too short");
        assert_eq!(said(case("Conflict", "Changed", serde_json::json!([{ "id": 7, "revision": 4 }]))), "Someone changed it first. Go back to see how it is now.");
        assert_eq!(said(case("Conflict", "Taken", serde_json::json!([{ "id": 7 }]))), "That is already taken.");
        assert_eq!(said(serde_json::json!({ "reason": "closed", "opens_at": 9 })), "Opens at: 9; Reason: closed");
        assert_eq!(said(serde_json::json!(["a", "b"])), "a; b");
        assert_eq!(said(serde_json::json!([])), "Return to the page to see its current state.");
        // A case named like a conflict's, of the program's own type, is its own.
        assert_eq!(said(case("Trade", "Taken", serde_json::json!([]))), "Taken.");
    }

    #[test]
    fn a_form_posted_to_an_action_goes_back_or_says_what_happened() {
        let form = Asked { accept: Some("text/html"), content_type: Some("application/x-www-form-urlencoded"), host: Some("app.test"), referer: Some("http://app.test/board"), ..Asked::default() };
        let ran = Answered { status: 200, content_type: Some("application/json"), body: r#"{"tag":"err","err":"Too late"}"#, action: Some(("rename", false)), permissions: &[], route_form: None };
        let back = for_browser(&form, &ran, &[], None).expect("a redirect");
        assert_eq!((back.status, back.location.as_deref()), (303, Some("/board#corvid-done")));
        let returned = for_browser(&form, &Answered { action: Some(("rename", true)), ..ran }, &[], None).expect("a page");
        assert_eq!(returned.status, 200);
        assert!(returned.page.is_some_and(|page| page.contains("Rename returned an error") && page.contains("Too late")));
        // Nobody signed in: the form's page says so; it is not sent away.
        let refused = Answered { status: 401, body: r#"{"error":"unauthenticated"}"#, ..ran };
        let said = for_browser(&form, &refused, &["/auth/google/login".to_string()], None).expect("a page");
        assert_eq!((said.status, said.location), (401, None));
        let said = said.page.expect("a page");
        assert!(said.contains("<h1>Sign in to continue</h1>") && said.contains("Rename needs you to be signed in."), "{said}");
        assert!(said.contains("<a href=\"/auth/google/login?next=%2Fboard\">Sign in</a>"), "{said}");
        // The same action called with JSON by a page's script keeps its JSON.
        assert_eq!(for_browser(&Asked { content_type: Some("application/json"), accept: Some("*/*"), ..form }, &ran, &[], None), None);
    }

    fn form_page(status: u16, body: serde_json::Value, facts: &ActionFacts<'_>) -> String {
        action_form(status, || body, false, "add_item", "/shelf".into(), facts).page.expect("a page")
    }

    /// A refused value: the action as a label, the rule's own sentence,
    /// and nothing a person cannot read.
    #[test]
    fn a_refused_value_is_one_thing_to_fix_in_the_authors_words() {
        let own_rule = serde_json::json!({
            "error": "invalid_input",
            "detail": "`owner_email`: Write an email address, like ana@example.com",
            "field": "NewItem.owner_email", "rule": "looks_like_email", "message": "Write an email address, like ana@example.com",
            "refused": [{ "path": "owner_email", "in": "body", "label": "Your email", "rule": "looks_like_email", "message": "Write an email address, like ana@example.com", "found": "\"nope\"", "value": "nope", "missing": false }],
        });
        let page = form_page(400, own_rule, &ActionFacts::default());
        assert!(page.contains("<h1>Add item: one thing to fix</h1>"), "{page}");
        assert!(page.contains("<p>Your email: Write an email address, like ana@example.com</p>"), "{page}");
        for hidden in ["NewItem", "looks_like_email", "add_item", "`"] {
            assert!(!page.contains(hidden), "a person is shown `{hidden}`: {page}");
        }
        assert!(page.contains("<a href=\"/shelf\">Back</a>"), "{page}");
    }

    /// A page that draws no form says each refused value as its entry
    /// does: the label, then the sentence. One style for a built-in rule,
    /// a value that was not sent and a rule of the program's own, and
    /// nothing is read out of `detail` or the keys beside the list.
    #[test]
    fn every_refused_value_is_said_from_its_entry_by_its_label() {
        let entry = |path: &str, label: &str, message: &str| serde_json::json!({ "path": path, "label": label, "message": message });
        let one = serde_json::json!({
            "error": "invalid_body", "path": "value_eur", "expected": "a number between 1 and 2000", "found": "0",
            "detail": "`value_eur`: Write a number between 1 and 2000.",
            "refused": [entry("value_eur", "Value eur", "Write a number between 1 and 2000.")],
        });
        assert_eq!(refused_values_said(&one), (1, "Value eur: Write a number between 1 and 2000.".to_string()));
        let three = serde_json::json!({
            "error": "invalid_form",
            "detail": "`value_eur`: Fill this in. (2 more values were refused.)",
            "refused": [entry("value_eur", "Value eur", "Fill this in."), entry("day", "Which Saturday", "Write the date as 2027-03-13."), entry("", "", "Send an object.")],
        });
        assert_eq!(refused_values_said(&three), (3, "Value eur: Fill this in. Which Saturday: Write the date as 2027-03-13. Send an object.".to_string()));
        let page = form_page(400, three.clone(), &ActionFacts::default());
        assert!(page.contains("<h1>Add item: three things to fix</h1>"), "{page}");
        // A route's failure page says the same, and not `detail` with its marks for code.
        let page = failure_page(400, &three, false, &[], Some("/"), None);
        assert!(page.contains("<p>Value eur: Fill this in. Which Saturday: Write the date as 2027-03-13. Send an object.</p>") && !page.contains('`'), "{page}");
        // An answer that lists no value says its detail.
        let whole = serde_json::json!({ "error": "invalid_form", "detail": "[0..0] form body is not form data" });
        assert_eq!(refused_values_said(&whole), (1, "form body is not form data".to_string()));
        assert_eq!(refused_values_said(&serde_json::json!({ "error": "invalid_form" })), (1, "A value was refused.".to_string()));
    }

    #[test]
    fn a_person_without_the_permission_is_told_which_and_how_to_change_who_they_are() {
        let refused = serde_json::json!({ "error": "insufficient authority" });
        let ways = ["/auth/google/login".to_string()];
        let permissions = ["shelf.remove".to_string()];
        let page = form_page(403, refused.clone(), &ActionFacts { permissions: &permissions, ways: &ways });
        assert!(page.contains("<h1>You cannot do this</h1>"), "{page}");
        assert!(page.contains("Add item needs the permission shelf.remove, which your account does not have."), "{page}");
        let several = ["shelf.remove".to_string(), "shelf.edit".to_string()];
        let page = form_page(403, refused.clone(), &ActionFacts { permissions: &several, ways: &ways });
        assert!(page.contains("the permissions shelf.remove, shelf.edit, and your account"), "{page}");
        assert!(page.contains("<a href=\"/auth/google/login?next=%2Fshelf\">Sign in as someone else</a>"), "{page}");
        // No permission declared to name: none is invented.
        let unnamed = form_page(403, refused, &ActionFacts::default());
        assert!(unnamed.contains("Add item needs a permission your account does not have."), "{unnamed}");
        // Another 403, such as a missing form token, is not called a missing permission.
        let token = form_page(403, PolicyRefusal::CSRF_FAILED.public_json(), &ActionFacts::default());
        assert!(!token.contains("permission"), "{token}");
    }

    /// A form without the session's token was answered with a sentence
    /// about cookies and headers, which a person can do nothing with.
    #[test]
    fn a_form_without_its_token_tells_a_person_to_reload() {
        let refused = PolicyRefusal::CSRF_FAILED.public_json();
        let page = form_page(403, refused.clone(), &ActionFacts::default());
        assert!(page.contains("<h1>This was not sent</h1>"), "{page}");
        assert!(page.contains("Go back, reload the page, and try again."), "{page}");
        assert!(page.contains("<a href=\"/shelf\">Back</a>"), "{page}");
        // What a person reads first says nothing of tokens, cookies or
        // headers; the developer's explanation is folded away after it.
        let (for_a_person, for_the_developer) = page.split_once("<details>").expect("a note for the developer");
        for word in ["CSRF", "csrf", "cookie", "header"] {
            assert!(!for_a_person.contains(word), "a person is shown `{word}`: {page}");
        }
        assert!(for_the_developer.starts_with("<summary>For the app's developer</summary>") && for_the_developer.contains("X-CSRF-Token"), "{page}");
        // A form posted to a route, not an action, says the same.
        let page = failure_page(403, &refused, false, &[], Some("/shelf"), None);
        assert!(page.contains("<h1>This was not sent</h1>") && page.contains("<details><summary>For the app's developer</summary>"), "{page}");
    }

    /// "See where it stands" led to the approval's JSON. A person reads
    /// where their request stands, and what it returned once it ran.
    #[test]
    fn an_approval_reads_as_where_the_request_stands() {
        let page = |view: serde_json::Value| approval_page(&view, false);
        let waiting = page(serde_json::json!({ "id": "serve-1-0", "action": "CloseAsRefunded", "status": "pending" }));
        assert!(waiting.contains("<h1>Waiting for approval</h1>"), "{waiting}");
        assert!(waiting.contains("Close as refunded is waiting for someone to approve it."), "{waiting}");
        assert!(waiting.contains("<a href=\"/\">Back</a>") && !waiting.contains("Open approvals"), "{waiting}");
        let approved = page(serde_json::json!({ "action": "CloseAsRefunded", "status": "approved", "result": "Ticket 1 refunded" }));
        assert!(approved.contains("<h1>Approved</h1>") && approved.contains("Close as refunded was approved and has run. It returned: Ticket 1 refunded"), "{approved}");
        let denied = page(serde_json::json!({ "action": "CloseAsRefunded", "status": "denied" }));
        assert!(denied.contains("<h1>Not approved</h1>") && denied.contains("so it did not run"), "{denied}");
        // Closed as denied, but it ran: it no longer needed the approval.
        // Telling the person it did not run would have them send it again.
        // A request that did not need its approval, and one closed the
        // same way by a release that stored it as denied, read alike.
        for stored in ["not_needed", "denied"] {
            let not_needed = page(serde_json::json!({ "action": "CloseAsRefunded", "status": stored, "ran": "yes", "result": "Ticket 1 refunded" }));
            assert!(not_needed.contains("<h1>Done</h1>") && not_needed.contains("Close as refunded has run. It turned out not to need approval, so there is no need to send it again. It returned: Ticket 1 refunded"), "{not_needed}");
            assert!(!not_needed.contains("did not run") && !not_needed.contains("not_needed") && !not_needed.contains("not approved"), "{not_needed}");
        }
        let unknown = page(serde_json::json!({ "action": "CloseAsRefunded", "status": "denied", "ran": "unknown" }));
        assert!(unknown.contains("may have run") && !unknown.contains("did not run"), "{unknown}");
        let expired = page(serde_json::json!({ "action": "CloseAsRefunded", "status": "expired" }));
        assert!(expired.contains("<h1>No longer waiting</h1>") && expired.contains("Send it again"), "{expired}");
        // A request with two approvals says which step was approved, then
        // where the last stands.
        let steps = serde_json::json!([{ "action": "CheckAccount", "status": "approved" }, { "action": "SendMoney", "status": "pending" }]);
        let second = page(serde_json::json!({ "action": "SendMoney", "status": "pending", "steps": steps }));
        assert!(second.contains("<h1>Waiting for approval</h1>") && second.contains("Check account was approved. Send money is waiting for someone to approve it."), "{second}");
        let steps = serde_json::json!([{ "action": "CheckAccount", "status": "approved" }, { "action": "SendMoney", "status": "denied" }]);
        let refused = page(serde_json::json!({ "action": "SendMoney", "status": "denied", "ran": "no", "steps": steps }));
        assert!(refused.contains("<h1>Not approved</h1>") && refused.contains("Check account was approved. Send money was not approved, so it did not run."), "{refused}");
        // A page a route answered is the program's markup: not put here.
        let a_page = page(serde_json::json!({ "action": "Publish", "status": "approved", "result_kind": "page", "result": "<script>x</script>" }));
        assert!(!a_page.contains("<script>x") && !a_page.contains("It returned"), "{a_page}");
        // What it returned is escaped like every word on the page.
        let marked = page(serde_json::json!({ "action": "Note", "status": "approved", "result": "<b>done</b>" }));
        assert!(marked.contains("&lt;b&gt;done&lt;/b&gt;"), "{marked}");
        // A reviewer is offered the approvals page.
        assert!(approval_page(&serde_json::json!({ "action": "Note", "status": "pending" }), true).contains("<a href=\"/__approvals\">Open approvals</a>"));
    }

    /// A person signed in without the permission a page needs was shown
    /// "Forbidden" and a "Back" to the page that had just refused them.
    #[test]
    fn a_page_the_person_may_not_open_says_why_and_leads_somewhere_else() {
        let refused = Answered { status: 403, content_type: Some("application/json"), body: r#"{"error":"insufficient authority"}"#, action: None, permissions: &[], route_form: None };
        let ways = ["/auth/google/login".to_string()];
        let opening = |path, referer| Asked { loading_a_page: true, accept: Some("text/html"), host: Some("app.test"), referer, path: Some(path), ..Asked::default() };
        let html = |asked: &Asked<'_>| for_browser(asked, &refused, &ways, None).expect("a page").page.expect("a page");

        // Reloaded, or reached straight after signing in: back is `/`.
        for referer in ["http://app.test/ledger", "http://app.test/ledger?tab=2", "http://app.test/auth/google/callback?code=x"] {
            let page = html(&opening("/ledger", Some(referer)));
            assert!(page.contains("<h1>You cannot open this page</h1>"), "{page}");
            assert!(page.contains("Your account does not have the permission this needs."), "{page}");
            assert!(page.contains("<a href=\"/auth/google/login?next=%2Fledger\">Sign in as someone else</a>"), "{page}");
            assert!(page.contains("<a href=\"/\">Back</a>") && !page.contains("Forbidden"), "{referer}: {page}");
        }
        // Reached from another page: back is that page.
        assert!(html(&opening("/ledger", Some("http://app.test/home"))).contains("<a href=\"/home\">Back</a>"));
        // The refused page is `/` itself: no "Back" that answers the same.
        assert!(!html(&opening("/", Some("http://app.test/"))).contains(">Back<"));
        // A form posted from a page goes back to that page, its own path or not.
        let posted = Asked { loading_a_page: false, ..opening("/ledger", Some("http://app.test/ledger")) };
        let page = html(&posted);
        assert!(page.contains("<h1>You cannot do this</h1>") && page.contains("<a href=\"/ledger\">Back</a>"), "{page}");
    }

    #[test]
    fn a_request_sent_for_approval_says_so_and_where_it_stands() {
        let waiting = serde_json::json!({ "status": "waiting", "approval_id": "serve-17-0", "poll": "/__approvals/serve-17-0" });
        let page = form_page(202, waiting.clone(), &ActionFacts::default());
        assert!(page.contains("<h1>Sent for approval</h1>") && page.contains("Add item is waiting for someone to approve it."), "{page}");
        assert!(page.contains("<a href=\"/__approvals/serve-17-0\">See where it stands</a>"), "{page}");
        // The person who asked cannot decide their own approval, so the
        // page never offers the approvals page.
        assert!(!page.contains("Open approvals") && !page.contains("href=\"/__approvals\""), "{page}");
        // An address that is not a path of this server is never a link.
        let elsewhere = form_page(202, serde_json::json!({ "poll": "//evil.example/x" }), &ActionFacts::default());
        assert!(!elsewhere.contains("evil.example"), "{elsewhere}");
    }

    /// A browser's form posted to a route behind `@approval` was shown the
    /// `202` receipt as raw JSON. It is shown the page an action's form is.
    #[test]
    fn a_routes_form_sent_for_approval_is_shown_the_same_page() {
        let receipt = crate::approval_answers::queued("serve-4-0").to_string();
        let form = Asked { accept: Some("text/html"), content_type: Some("application/x-www-form-urlencoded"), host: Some("app.test"), referer: Some("http://app.test/refunds/new"), ..Asked::default() };
        let waited = Answered { status: 202, content_type: Some("application/json"), body: &receipt, action: None, permissions: &[], route_form: Some("Ask for a refund") };
        let answer = for_browser(&form, &waited, &[], None).expect("a page");
        assert_eq!((answer.status, &answer.location), (202, &None));
        let page = answer.page.clone().expect("a page");
        assert!(page.contains("<h1>Sent for approval</h1>") && page.contains("Ask for a refund is waiting for someone to approve it."), "{page}");
        assert!(page.contains("<a href=\"/__approvals/serve-4-0\">See where it stands</a>") && page.contains("<a href=\"/refunds/new\">Back</a>"), "{page}");
        assert!(!page.contains("approval_id") && !page.contains("Open approvals"), "{page}");
        // The same as an action's form, word for word but the name.
        let action = for_browser(&form, &Answered { action: Some(("ask_for_a_refund", false)), route_form: None, ..waited }, &[], None).expect("a page");
        assert_eq!(action, answer);
        // A program, and a route's own 202 that is no approval, keep the JSON.
        assert_eq!(for_browser(&Asked { accept: Some("application/json"), ..form }, &waited, &[], None), None);
        let own = Answered { body: r#"{"approval_id":"mine","poll":"/elsewhere"}"#, ..waited };
        assert_eq!(for_browser(&form, &own, &[], None), None);
    }
}
