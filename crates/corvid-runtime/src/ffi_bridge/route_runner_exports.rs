//! The calls a built server's route runner makes (native route handlers
//! NR-1, `docs/proposals/native-route-handlers.md`).
//!
//! The server's wrapper matches each request to a route and runs the
//! program's route runner once for it. The request is handed over in the
//! environment:
//!
//! - `CORVID_ROUTE`: the route's position in the runner's table;
//! - `CORVID_ROUTE_PATH`: a JSON object of the path's raw segments by name;
//! - `CORVID_ROUTE_QUERY`: the raw query string.
//!
//! The runtime reads each parameter record as `corvid serve` reads it:
//! - every field's text becomes public JSON by its text shape
//!   (`request_text_json`);
//! - a query field's texts are read by its shape (`field_texts`);
//! - the record is decoded through the compiled plan.
//!
//! A value that is not of its type is answered as serve answers it, a 400
//! with `{"error", "detail"}` and the same words: the runner prints that body
//! and exits with [`BAD_REQUEST_EXIT`]. A handled request prints the
//! handler's answer and exits 0.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::OnceLock;

use corvid_public_json::request_text::{field_text_refused, field_texts, request_text_json, FieldTexts};
use corvid_types::text_parameters::{QueryFieldShape, TextShape};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::abi::CorvidString;

/// The exit status of a request the route refused before its handler ran:
/// the wrapper answers 400 with what the runner printed.
pub const BAD_REQUEST_EXIT: i32 = 3;

/// What the compiler knows about the program's routes, by position.
#[derive(Deserialize)]
struct RouteTable {
    routes: Vec<RouteEntry>,
}

#[derive(Deserialize)]
struct RouteEntry {
    /// `METHOD /path/{param}`, for messages.
    route: String,
    path: Vec<TextField>,
    query: Option<Vec<QueryField>>,
}

#[derive(Deserialize)]
struct TextField {
    name: String,
    shape: TextShape,
}

#[derive(Deserialize)]
struct QueryField {
    name: String,
    shape: QueryFieldShape,
}

/// The request this run serves.
struct Request {
    route: usize,
    path: HashMap<String, String>,
    query: HashMap<String, Vec<String>>,
    table: RouteTable,
}

static REQUEST: OnceLock<Request> = OnceLock::new();

fn stop(message: String) -> ! {
    eprintln!("corvid: {message}");
    std::process::exit(1)
}

/// Answer the request as `corvid serve` answers a refused one, and end the
/// run.
fn bad_request(kind: &str, detail: &str) -> ! {
    println!("{}", json!({ "error": kind, "detail": detail }));
    use std::io::Write;
    let _ = std::io::stdout().flush();
    std::process::exit(BAD_REQUEST_EXIT)
}

fn request() -> &'static Request {
    REQUEST.get().unwrap_or_else(|| stop("internal compiler error: a route runner read its request before selecting its route".into()))
}

/// The position of the route the request was matched to, after reading
/// the request from the environment.
///
/// # Safety
/// `table` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_select(table: CorvidString) -> i64 {
    let table: RouteTable = serde_json::from_str(unsafe { table.as_str() })
        .unwrap_or_else(|error| stop(format!("internal compiler error: the route runner's table does not read: {error}")));
    let var = |name: &str| std::env::var(name).ok();
    let route = var("CORVID_ROUTE")
        .and_then(|text| text.parse::<usize>().ok())
        .filter(|route| *route < table.routes.len())
        .unwrap_or_else(|| stop("a route runner serves one request: its server sets CORVID_ROUTE to the route it matched".into()));
    let path: HashMap<String, String> = match var("CORVID_ROUTE_PATH") {
        Some(text) => serde_json::from_str(&text).unwrap_or_else(|error| stop(format!("CORVID_ROUTE_PATH is not an object of path segments: {error}"))),
        None => HashMap::new(),
    };
    let mut query: HashMap<String, Vec<String>> = HashMap::new();
    for pair in var("CORVID_ROUTE_QUERY").unwrap_or_default().split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let decode = |text: &str| corvid_text::decode_form_component(text).unwrap_or_else(|problem| bad_request("invalid_query", &problem));
        query.entry(decode(key)).or_default().push(decode(value));
    }
    if REQUEST.set(Request { route, path, query, table }).is_err() {
        stop("internal compiler error: a route runner selected its route twice".into());
    }
    route as i64
}

/// The raw text the decoder refused at `place` (`id`, `tags[1]`), for the
/// message.
fn raw_at<'a>(texts: &'a HashMap<String, Vec<String>>, place: &str) -> Option<&'a str> {
    let (field, index) = match place.split_once('[') {
        Some((field, rest)) => (field, rest.trim_end_matches(']').parse::<usize>().ok()),
        None => (place, None),
    };
    texts.get(field).and_then(|values| values.get(index.unwrap_or(0))).map(String::as_str)
}

/// Decode `record`, the JSON built from the request's `texts`, through the
/// plan, or the field it refused and why, as serve words it: "`raw` is not
/// ...".
///
/// # Safety
/// As for `corvid_json_decode_typed`.
unsafe fn decode_record(
    record: Value,
    texts: &HashMap<String, Vec<String>>,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> Result<i64, (String, String)> {
    match unsafe { super::typed_json::native_value_from_json_located(&record, plan, plan_len, typeinfos) } {
        Ok(bits) => Ok(bits),
        Err(error) => {
            let place = error.path.trim_start_matches('.').to_string();
            let field = place.split('[').next().unwrap_or("").to_string();
            let problem = match raw_at(texts, &place) {
                Some(raw) => format!("`{raw}` is not {}", error.expected),
                None => error.message(),
            };
            Err((field, problem))
        }
    }
}

/// The request's `path` record, decoded through its plan.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the route's `path` type.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_path(plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    let request = request();
    let entry = &request.table.routes[request.route];
    let mut record = serde_json::Map::new();
    let mut texts = HashMap::new();
    for field in &entry.path {
        let raw = request
            .path
            .get(&field.name)
            .unwrap_or_else(|| bad_request("invalid_path_param", &format!("{}: missing or invalid path parameter", field.name)));
        let value = request_text_json(raw, field.shape).unwrap_or_else(|problem| bad_request("invalid_path_param", &format!("{}: {problem}", field.name)));
        record.insert(field.name.clone(), value);
        texts.insert(field.name.clone(), vec![raw.clone()]);
    }
    unsafe { decode_record(Value::Object(record), &texts, plan, plan_len, typeinfos) }
        .unwrap_or_else(|(field, problem)| bad_request("invalid_path_param", &format!("{field}: {problem}")))
}

/// The request's `query` record, decoded through its plan.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the route's `query` type.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_query(plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    let request = request();
    let entry = &request.table.routes[request.route];
    let Some(fields) = &entry.query else {
        stop(format!("internal compiler error: the route `{}` reads a query it does not declare", entry.route))
    };
    let mut record = serde_json::Map::new();
    let refused = |name: &str, problem: &str| bad_request("invalid_query", &field_text_refused("query", name, problem));
    for field in fields {
        let given = request.query.get(&field.name).map(Vec::as_slice).unwrap_or(&[]);
        let text = |shape: QueryFieldShape| match shape {
            QueryFieldShape::One(text) | QueryFieldShape::Optional(text) | QueryFieldShape::Repeated(text) => text,
        };
        let one = |raw: &str| request_text_json(raw, text(field.shape)).unwrap_or_else(|problem| refused(&field.name, &problem));
        let value = match field_texts(given, field.shape, "query", &field.name) {
            Ok(FieldTexts::One(raw)) => one(raw),
            Ok(FieldTexts::Absent) => Value::Null,
            Ok(FieldTexts::Many(values)) => Value::Array(values.iter().map(|raw| one(raw)).collect()),
            Err(problem) => bad_request("invalid_query", &problem),
        };
        record.insert(field.name.clone(), value);
    }
    unsafe { decode_record(Value::Object(record), &request.query, plan, plan_len, typeinfos) }.unwrap_or_else(|(field, problem)| bad_request("invalid_query", &field_text_refused("query", &field, &problem)))
}

/// The handler's answer, printed for the server: its public JSON, encoded
/// through the plan of the route's answer type, or a page's text as it is.
/// Returns 0.
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`, `plan_len`
/// and `typeinfos` as for `corvid_json_decode_typed`; `page` is 1 for an
/// `html` route, whose answer is a `String`.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_answered(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, page: i64) -> i64 {
    let answer = unsafe { super::typed_json::native_value_to_json(value, plan, plan_len, typeinfos) }
        .unwrap_or_else(|reason| stop(format!("the route's answer has no public JSON form: {reason}")));
    match (page != 0, answer) {
        (true, Value::String(text)) => print!("{text}"),
        (_, answer) => print!("{answer}"),
    }
    // The compiled `main` is not Rust's, so nothing flushes standard output
    // at exit: an answer without a final newline would be lost.
    use std::io::Write;
    let _ = std::io::stdout().flush();
    0
}
