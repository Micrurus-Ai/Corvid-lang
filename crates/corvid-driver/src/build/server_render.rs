//! Generated-server source rendering.
//!
//! `corvid build --target server` emits a Rust crate (Cargo.toml +
//! src/main.rs) wrapping the user's Corvid program in either an
//! Axum HTTP server (when at least one `route` decl is present) or
//! a minimal `TcpListener`-based handler (otherwise). This module
//! owns those template renderers plus the small naming helpers
//! that pick the package, binary, and crate-root paths.

use std::path::{Path, PathBuf};

pub(super) fn server_binary_path_for(out_dir: &Path, stem: &str) -> PathBuf {
    if cfg!(windows) {
        out_dir.join(format!("{stem}_server.exe"))
    } else {
        out_dir.join(format!("{stem}_server"))
    }
}

/// The generated server crate's package name: the program's stem and a
/// short hash of the directory the crate is written to. With a shared
/// `CARGO_TARGET_DIR`, two programs with the same file name built at once
/// would otherwise build one package to one executable path, and one build
/// could copy out the other's server. The hash keeps each program's
/// executable apart while their dependencies stay shared in the cache.
pub(super) fn server_package_name(stem: &str, server_dir: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut out = String::from("corvid_generated_");
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let place = server_dir.canonicalize().unwrap_or_else(|_| server_dir.to_path_buf());
    let mut hasher = std::hash::DefaultHasher::new();
    place.hash(&mut hasher);
    out.push_str(&format!("_{:08x}", hasher.finish() as u32));
    out
}

#[cfg(test)]
mod caller_left_tests {
    /// A stream's caller who leaves is recorded as having left only if the
    /// reader that sees the runner stop also sees the caller gone. So the
    /// stream's body closes its frames before it stops the runner: stopped
    /// first, a reader between the two records a run that failed by itself.
    /// The order is a window of a few instructions, which a test against a
    /// running server meets only now and then, so it is held here.
    #[test]
    fn a_stream_s_body_says_its_caller_left_before_it_stops_the_runner() {
        let source = include_str!("server_render.rs");
        // Written in two halves so this test's own text is not found.
        let marker = concat!("impl Drop for Runner", "Frames {{");
        let drop = source.split(marker).nth(1).expect("the stream body stops its runner when dropped");
        let drop = &drop[..drop.find("\n}}").expect("the drop ends")];
        let closed = drop.find("self.frames.close();").expect("the body closes its frames when dropped");
        let killed = drop.find(".kill()").expect("the body stops its runner when dropped");
        assert!(closed < killed, "the frames close before the runner is stopped:\n{drop}");
    }
}

#[cfg(test)]
mod embedded_rule_tests {
    use super::{render_axum_server_source, HandlerFile, ServedEventScripts};
    use std::path::Path;

    /// A built server hides secrets in its log by the same rules as the
    /// runtime: the files it carries are the `corvid-text` files, word for
    /// word, so a change to a rule reaches both servers.
    #[test]
    fn a_built_server_carries_the_secret_rules_of_corvid_text_word_for_word() {
        let events = ServedEventScripts { scripts: Vec::new(), events_tag: String::new(), quantity_tag: String::new() };
        let source = render_axum_server_source(&HandlerFile { beside: Path::new("../bin/main-routes"), digest: &[0; 32], built_for_tests: false }, &[], false, false, false, false, false, "", "{}", "{}", &events, None, &[], &[]);
        let text = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corvid-text/src");
        for (module, file) in [("library_error", "library_error.rs"), ("secret_names", "secret_names.rs"), ("address_credentials", "address_credentials.rs"), ("url_component", "url_component.rs")] {
            let on_disk = std::fs::read_to_string(text.join(file)).unwrap();
            assert!(source.contains(&format!("mod {module} {{\n{on_disk}\n}}")), "the built server carries corvid-text's {file} as it is");
        }
    }
}

#[cfg(test)]
mod package_name_tests {
    use super::server_package_name;

    #[test]
    fn two_programs_with_one_name_build_apart_and_one_program_builds_alike() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let name = server_package_name("shop", first.path());
        assert!(name.starts_with("corvid_generated_shop_"), "{name}");
        assert_eq!(name, server_package_name("shop", first.path()), "the same program keeps its package");
        assert_ne!(name, server_package_name("shop", second.path()), "another program named `shop` gets its own");
    }
}

pub(super) fn render_server_cargo_toml(package: &str, live: bool) -> String {
    // A program with a `live` route serves its socket with axum's `ws`.
    let axum = if live { r#"{ version = "0.7", features = ["ws"] }"# } else { r#""0.7""# };
    // The live socket runs a page's action calls side by side.
    let futures = if live { "futures = \"0.3\"\n" } else { "" };
    format!(
        r#"[package]
name = "{package}"
version = "0.0.0"
edition = "2021"

[workspace]

[dependencies]
axum = {axum}
tokio = {{ version = "1", features = ["full"] }}
tower-http = {{ version = "0.6", features = ["compression-full", "trace"] }}
hmac = "0.12"
sha2 = "0.10"
subtle = "2.6"
ed25519-dalek = {{ version = "2", features = ["std"] }}
getrandom = "0.3"
base64 = "0.22"
serde = {{ version = "1", features = ["derive"] }}
serde_json = {{ version = "1", features = ["raw_value"] }}
tokio-stream = "0.1"
{futures}"#
    )
}

/// The form-controls scripts a built server sends at `/target/wasm/`, and
/// the tags its route runner attaches to a page (empty: none): the
/// project's own compiled scripts, or the default one.
pub(super) struct ServedEventScripts {
    pub scripts: Vec<(&'static str, &'static str, ServedBytes)>,
    pub events_tag: String,
    pub quantity_tag: String,
}

/// A script's bytes: text Corvid ships, or a file the build copied beside
/// the server's source, which the server embeds, with its tag.
pub(super) enum ServedBytes {
    Text(&'static str),
    File(std::path::PathBuf, String),
}

/// A route that sends a fixed file by `corvid_runtime::asset_cache`'s rule,
/// as `corvid serve` sends it: with its tag, `304` for a copy the browser
/// holds, and how long it may be kept. A `versioned` file is one under
/// `/target/wasm/`, which a page asks for at its tag. The tag is computed
/// here, at build time, from the bytes the server embeds.
pub(super) fn fixed_file_route(path: &str, mime: &str, bytes: &ServedBytes, versioned: bool) -> String {
    let (digest, body) = match bytes {
        ServedBytes::Text(text) => (corvid_runtime::asset_tag::digest(text.as_bytes()), format!("{text:?}.as_bytes()")),
        ServedBytes::File(file, digest) => (digest.clone(), format!("&include_bytes!({:?})[..]", file.display().to_string())),
    };
    format!(
        "\n        .route({path:?}, get(|axum::extract::RawQuery(query): axum::extract::RawQuery, headers: axum::http::HeaderMap| async move {{ fixed_file(query, &headers, {digest:?}, {versioned}, {mime:?}, {body}) }}))"
    )
}

/// [`fixed_file_route`] for text made while building, such as a script
/// written from the program's contract.
pub(super) fn fixed_text_route(path: &str, mime: &str, text: &str, versioned: bool) -> String {
    let digest = corvid_runtime::asset_tag::digest(text.as_bytes());
    format!(
        "\n        .route({path:?}, get(|axum::extract::RawQuery(query): axum::extract::RawQuery, headers: axum::http::HeaderMap| async move {{ fixed_file(query, &headers, {digest:?}, {versioned}, {mime:?}, {text:?}.as_bytes()) }}))"
    )
}

/// The route runner a server launches: where it is from the server's own
/// binary, the SHA-256 of the file the build made, which the server
/// checks before it starts so it never runs a runner another build left,
/// and whether the build was for tests, which the server and its runners
/// both carry from that one build.
pub(super) struct HandlerFile<'a> {
    pub beside: &'a Path,
    pub digest: &'a [u8; 32],
    pub built_for_tests: bool,
}

/// What a built server whose program calls Python says before it checks
/// and starts Python, which can take seconds, so a slow start is not taken
/// for a hung one.
pub(crate) const PREPARING_PYTHON: &str = "corvid: preparing Python for this program's calls; the server listens once it is ready";

pub(super) fn render_axum_server_source(
    handler_file: &HandlerFile<'_>,
    routes: &[corvid_codegen_cl::route_runner::RunnerRoute],
    signs_in: bool,
    grants: bool,
    assistants: bool,
    checks_tables: bool,
    checks_python: bool,
    forms_script: &str,
    openapi: &str,
    contract_asked: &str,
    events: &ServedEventScripts,
    live: Option<&super::live_socket_render::LiveSocket>,
    assets: &[(String, &'static str, ServedBytes)],
    start_route_lines: &[String],
) -> String {
    // The routes it lists as it starts, as `corvid serve` lists them.
    let start_route_lines = start_route_lines.iter().map(|line| format!("{line:?}")).collect::<Vec<_>>().join(", ");
    // A program with a `live` route: its socket, the live client's
    // modules, the listening runner, and the commits route runners report
    // (`live_socket_render`).
    let live_routes = live.map(super::live_socket_render::routes).unwrap_or_default();
    let live_module = live.map(super::live_socket_render::render_module).unwrap_or_default();
    // A program with actions gives run receipts (`run_receipts_render`).
    let gives_receipts = routes.iter().any(|route| route.action.is_some());
    let runs_routes = if gives_receipts { super::run_receipts_render::routes() } else { "" };
    // The module is always there, since the request handler names it; a
    // program without actions never reaches it.
    let runs_module = super::run_receipts_render::render_module();
    // Always there, since `main` names it; a program that imports no
    // Python starts no host.
    let python_host_module = super::python_host_render::render_module();
    let server_start_module = super::server_start_render::render_module();
    let start_progress_module = include_str!("start_progress_template.rs");
    let live_start = if live.is_some() { "\n    live::start()?;" } else { "" };
    let live_shutdown = if live.is_some() { "\n            live::shut_down();" } else { "" };
    // What a server that calls Python says before preparing it.
    let preparing_python = format!("{PREPARING_PYTHON:?}");
    // How long a stopped server gives its requests in flight: the one
    // deadline both servers keep (`corvid_runtime::server_stop`).
    let drain_seconds = corvid_runtime::server_stop::DRAIN_SECONDS;
    let draining = corvid_runtime::server_stop::DRAINING;
    let deadline_passed = corvid_runtime::server_stop::deadline_passed();
    // Where a server that keeps sessions keeps them is chosen by its
    // operator, in the runtime's words (`corvid_runtime::data_dir`).
    let data_dir_env = format!("{:?}", corvid_runtime::data_dir::DATA_DIR_ENV);
    let state_env = format!("{:?}", corvid_runtime::data_dir::STATE_ENV);
    let keeps_nothing = format!("{:?}", corvid_runtime::data_dir::KEEPS_NOTHING);
    let state_not_declared = format!("{:?}", corvid_runtime::data_dir::STATE_NOT_DECLARED);
    // The settings a server refuses to start with, in the runtime's words.
    let retired_settings = format!("{:?}", corvid_runtime::retired_settings::RETIRED);
    let cannot_start = format!("{:?}", corvid_runtime::retired_settings::CANNOT_START);
    let retiring_settings = format!("{:?}", corvid_runtime::retired_settings::RETIRING);
    let built_for_tests = handler_file.built_for_tests;
    let test_switches_source = corvid_runtime::TEST_SWITCHES_SOURCE;
    // Which route a path reaches, decided by the code `corvid serve` runs.
    let route_path_source = corvid_runtime::ROUTE_PATH_SOURCE;
    let live_candidates = if live.is_some() { "match_route(&path).into_iter().filter(|(index, _)| !live::ENTRIES.contains(index)).collect::<Vec<_>>()" } else { "match_route(&path)" };
    let live_report = if live.is_some() { ".env(live::REPORT_COMMITS_ENV, \"1\")" } else { "" };
    let live_heard = if live.is_some() { "if let Some(commit) = line.strip_prefix(live::COMMITTED_LINE) { live::heard(commit); continue; }\n                " } else { "" };
    // The script that sends a page's forms: the bytes `corvid serve` sends
    // (`crate::forms_script`), at the same address, with the tag a page
    // loads it by, which the route runner attaches by the same rule.
    let forms_script_tag_env = format!("{:?}", corvid_runtime::page_forms::FORMS_SCRIPT_TAG_ENV);
    let forms_script_tag = format!("{:?}", corvid_runtime::page_forms::script_tag(corvid_runtime::page_forms::FORMS_SCRIPT_NAME, forms_script.as_bytes()));
    let openapi = format!("{openapi:?}");
    let contract_asked = format!("{contract_asked:?}");
    let contract_check_env = format!("{:?}", corvid_runtime::ffi_bridge::CONTRACT_CHECK_ENV);
    // The modules the forms script imports, served beside it: a browser
    // fails the whole script when one is missing.
    let forms_imports_routes: String = corvid_runtime::page_forms::FORMS_SCRIPT_IMPORTS
        .iter()
        .map(|(name, module)| fixed_file_route(&format!("/target/wasm/{name}"), "text/javascript; charset=utf-8", &ServedBytes::Text(module), true))
        .collect();
    let handler = handler_file.beside.to_string_lossy().replace('\\', "\\\\");
    let handler_digest = format!("{:?}", handler_file.digest);
    // Whether the program answers `/favicon.ico` itself.
    let declares_favicon = routes
        .iter()
        .any(|route| route.method.eq_ignore_ascii_case("GET") && route.path == corvid_runtime::page_icon::FAVICON_PATH);
    // The `GET` addresses the program answers itself, which a fixed script
    // that yields to a route leaves to it.
    let routes_declared: Vec<(String, String)> = routes.iter().map(|route| (route.method.clone(), route.path.clone())).collect();
    // The routes the handler, a route runner, serves, by the position it
    // reads. None: the handler is the
    // program's entry, run for every GET, as before routes ran natively.
    // The headers each route's provider signs with, for a `verified` route
    // (`corvid_runtime::webhook_route`); empty for any other route.
    let webhook_headers = routes
        .iter()
        .map(|route| format!("&{:?}", route.verified.as_ref().map(|clause| corvid_runtime::webhook_route::RouteWebhook::header_names(&clause.scheme)).unwrap_or_default()))
        .collect::<Vec<_>>()
        .join(", ");
    let verifies_webhooks = routes.iter().any(|route| route.verified.is_some());
    let webhooks_check_env = format!("{:?}", corvid_runtime::ffi_bridge::WEBHOOKS_CHECK_ENV);
    // A route that holds a large upload on disk: the server checks before
    // it listens that its runners can, as `corvid serve` checks at start.
    let holds_uploads = routes.iter().any(|route| matches!(&route.body, Some(corvid_codegen_cl::route_runner::RunnerBody::Upload(upload)) if upload.disk_over_bytes.is_some()));
    let held_uploads_check_env = format!("{:?}", corvid_runtime::ffi_bridge::HELD_UPLOADS_CHECK_ENV);
    // A route that keeps an upload for approval: the server checks before
    // it listens that the kept-uploads folder is private, and removes what
    // a stopped server left in it.
    let keeps_uploads = routes.iter().any(|route| route.approval.is_some() && matches!(&route.body, Some(corvid_codegen_cl::route_runner::RunnerBody::Upload(_))));
    let kept_uploads_check_env = format!("{:?}", corvid_runtime::ffi_bridge::KEPT_UPLOADS_CHECK_ENV);
    // A program that imports Python: the server asks its runner once, before
    // it listens, whether the machine has what the Python calls need.
    let python_check_env = format!("{:?}", corvid_runtime::ffi_bridge::PYTHON_CHECK_ENV);
    let route_headers_env = format!("{:?}", corvid_runtime::ffi_bridge::ROUTE_HEADERS_ENV);
    // What says a page script fetched a page, for the runner's one rule
    // (`corvid_runtime::page_part`), and the `Vary` a page answers with.
    let page_fetch_headers = format!("{:?}", corvid_runtime::page_part::FETCH_HEADERS);
    let page_fetch_headers_env = format!("{:?}", corvid_runtime::page_part::FETCH_HEADERS_ENV);
    let page_vary = format!("{:?}", corvid_runtime::page_part::VARY);
    // How long each route's request may run, by its position in `ROUTES`,
    // and the sentence a request past it is answered with, in the
    // runtime's words (`corvid_runtime::request_limit`). A request that
    // belongs to no one route (a sign-in, a person's approval, which
    // resumes whichever request it decides) runs under the longest limit
    // the program declares, so it is never cut shorter than a route.
    let rendered_limit = |limit: corvid_ast::RequestLimit| match limit {
        corvid_ast::RequestLimit::Undeclared => "RequestLimit::Undeclared".to_string(),
        corvid_ast::RequestLimit::NoLimit => "RequestLimit::NoLimit".to_string(),
        corvid_ast::RequestLimit::Seconds(seconds) => format!("RequestLimit::Seconds({seconds}, {:?})", corvid_runtime::request_limit::late_sentence(seconds)),
    };
    let route_limits = routes.iter().map(|route| rendered_limit(route.limit)).collect::<Vec<_>>().join(", ");
    let widest_limit = rendered_limit(corvid_ast::RequestLimit::longest(routes.iter().map(|route| route.limit)));
    let late_code = format!("{:?}", corvid_runtime::request_limit::LATE_CODE);
    let late_status = corvid_runtime::request_limit::LATE_STATUS;
    let runner_stop_grace_ms = corvid_runtime::request_limit::RUNNER_STOP_GRACE.as_millis();
    let routes = routes
        .iter()
        .map(|route| format!("({:?}, {:?}, {}, {:?}, {}, {})", route.method, route.path, route.page, route.body.as_ref().map_or("", |body| body.kind()), route.stream, route.policy.as_ref().is_some_and(|policy| policy.reads_a_session(signs_in))))
        .collect::<Vec<_>>()
        .join(", ");
    // The public failure answers come from the mapping `corvid serve`
    // uses, embedded as string literals so the server stays standalone.
    use crate::public_failure::{handler_failed, handler_not_started, TIMEOUT_DETAIL};
    let handler_failed_detail = format!("{:?}", handler_failed().detail);
    let handler_not_started_detail = format!("{:?}", handler_not_started().detail);
    let (timeout_before, timeout_after) = (format!("{:?}", TIMEOUT_DETAIL[0]), format!("{:?}", TIMEOUT_DETAIL[1]));
    let body_limit = crate::request_limits::REQUEST_BODY_LIMIT_BYTES;
    let drain_bytes = crate::request_limits::REFUSED_BODY_DRAIN_BYTES;
    let drain_millis = crate::request_limits::REFUSED_BODY_DRAIN_MILLIS;
    // What the route runner tells the server, from the runtime that says it.
    let bad_request_exit = corvid_runtime::ffi_bridge::BAD_REQUEST_EXIT;
    let unauthenticated_exit = corvid_runtime::ffi_bridge::UNAUTHENTICATED_EXIT;
    let forbidden_exit = corvid_runtime::ffi_bridge::FORBIDDEN_EXIT;
    let answer_exit = corvid_runtime::ffi_bridge::ANSWER_EXIT;
    let run_action_exit = corvid_runtime::ffi_bridge::RUN_ACTION_EXIT;
    let run_line = format!("{:?}", corvid_runtime::ffi_bridge::RUN_LINE);
    let ready_check_env = format!("{:?}", corvid_runtime::ffi_bridge::READY_CHECK_ENV);
    let not_ready_body = format!("{:?}", serde_json::json!({ "error": corvid_runtime::readiness::NOT_READY }).to_string());
    let answer_line = format!("{:?}", corvid_runtime::ffi_bridge::ANSWER_LINE);
    let activity_line = format!("{:?}", corvid_runtime::ffi_bridge::ACTIVITY_LINE);
    let body_too_large_error = format!("{:?}", crate::request_limits::BODY_TOO_LARGE_ERROR);
    let body_too_large_detail = format!("{:?}", crate::request_limits::BODY_TOO_LARGE_DETAIL);
    let admitted_line = format!("{:?}", corvid_runtime::ffi_bridge::ADMITTED_LINE);
    let progress_line = format!("{:?}", corvid_runtime::run_receipts::PROGRESS_LINE);
    let private_dir_env = format!("{:?}", corvid_runtime::ffi_bridge::PRIVATE_DIR_ENV);
    let activity_end_items_env = format!("{:?}", corvid_runtime::ffi_bridge::ACTIVITY_END_ITEMS_ENV);
    let activity_end_caller_left_env = format!("{:?}", corvid_runtime::ffi_bridge::ACTIVITY_END_CALLER_LEFT_ENV);
    let activity_ended_line = format!("{:?}", corvid_runtime::ffi_bridge::ACTIVITY_ENDED_LINE);
    let caller_left_unanswered = format!("{:?}", corvid_runtime::activity::CALLER_LEFT_UNANSWERED);
    let returned_error_line = format!("{:?}", corvid_runtime::ffi_bridge::RETURNED_ERROR_LINE);
    let returned_refusal_mark = format!("{:?}", corvid_runtime::ffi_bridge::RETURNED_REFUSAL_MARK);
    let keep_line = format!("{:?}", corvid_runtime::ffi_bridge::KEEP_LINE);
    let keep_answer_env = format!("{:?}", corvid_runtime::ffi_bridge::KEEP_ANSWER_ENV);
    let dev_sign_in_env = format!("{:?}", corvid_runtime::sign_in::dev::DEV_SIGN_IN_ENV);
    let server_listen_env = format!("{:?}", corvid_runtime::sign_in::plain_http_here::SERVER_LISTEN_ENV);
    let sign_in_route_count = corvid_runtime::sign_in::ROUTES.len();
    let sign_in_routes = corvid_runtime::sign_in::ROUTES
        .iter()
        .map(|(path, name, methods)| format!("({path:?}, {name:?}, &{methods:?})"))
        .collect::<Vec<_>>()
        .join(", ");
    // The fixed scripts a page loads (`corvid_runtime::page_scripts`): the
    // list, and the bytes, `corvid serve` sends, each at its own address.
    let fixed_scripts = corvid_runtime::page_scripts::served_by(|path| {
        routes_declared.iter().any(|(method, route_path)| method.eq_ignore_ascii_case("GET") && route_path == path)
    });
    // The form-controls script a page with controls loads, when the program
    // does not answer its address itself: served, and its tag passed to the
    // runner, which attaches it by `corvid serve`'s rule. Empty: none.
    let events_script_tag_env = format!("{:?}", corvid_runtime::page_scripts::EVENTS_SCRIPT_TAG_ENV);
    let events_script_tag = format!("{:?}", events.events_tag);
    let quantity_script_tag_env = format!("{:?}", corvid_runtime::page_scripts::QUANTITY_SCRIPT_TAG_ENV);
    let quantity_script_tag = format!("{:?}", events.quantity_tag);
    let events_script_route: String = events
        .scripts
        .iter()
        .map(|(name, mime, bytes)| fixed_file_route(&format!("/target/wasm/{name}"), mime, bytes, true))
        .collect();
    let fixed_script_routes: String = fixed_scripts
        .iter()
        .map(|script| fixed_file_route(&script.path(), "text/javascript; charset=utf-8", &ServedBytes::Text(script.body), true))
        .collect();
    let favicon_route = if declares_favicon {
        String::new()
    } else {
        fixed_file_route(corvid_runtime::page_icon::FAVICON_PATH, corvid_runtime::page_icon::ICON_TYPE, &ServedBytes::Text(corvid_runtime::page_icon::ICON_SVG), false)
    };
    // Corvid's look, its icon and the forms script, at their addresses
    // under `/target/wasm/`, by the rule `corvid serve` sends them by.
    let look_route = fixed_file_route(corvid_runtime::page_look::LOOK_PATH, "text/css; charset=utf-8", &ServedBytes::Text(corvid_runtime::page_look::LOOK_CSS), true);
    let icon_route = fixed_file_route(corvid_runtime::page_icon::ICON_PATH, corvid_runtime::page_icon::ICON_TYPE, &ServedBytes::Text(corvid_runtime::page_icon::ICON_SVG), true);
    let forms_route = fixed_text_route(corvid_runtime::page_forms::FORMS_SCRIPT_PATH, "text/javascript; charset=utf-8", forms_script, true);
    // The project's public assets, embedded by the build, and the script a
    // page that streams loads, as `corvid serve` sends each.
    let asset_routes: String = assets.iter().map(|(name, mime, bytes)| fixed_file_route(&format!("/assets/{name}"), mime, bytes, false)).collect();
    let stream_route = format!(
        "\n        .route({:?}, get(|| async {{ let mut response = ([(axum::http::header::CONTENT_TYPE, {:?})], {:?}).into_response(); response.extensions_mut().insert(FixedFile); response }}))",
        corvid_runtime::page_stream::SCRIPT_PATH,
        corvid_runtime::page_stream::SCRIPT_TYPE,
        corvid_runtime::page_stream::SCRIPT
    );
    let asset_cache_source = corvid_runtime::ASSET_CACHE_SOURCE;
    let process_end_source = corvid_runtime::PROCESS_END_SOURCE;
    let answer_headers_source = corvid_runtime::ANSWER_HEADERS_SOURCE;
    let session_cookie = format!("{:?}", corvid_runtime::route_policy::SESSION_COOKIE);
    let feed_cache_control = format!("{:?}", corvid_runtime::activity_feed::CACHE_CONTROL);
    // Whether any entry waits for approval, and how its runner is asked
    // to answer the approvals (`corvid_runtime::ffi_bridge::APPROVALS_ENV`).
    let approvals_env = format!("{:?}", corvid_runtime::ffi_bridge::APPROVALS_ENV);
    // The variable that asks the runner to answer a grant route
    // (`corvid_runtime::ffi_bridge::DELEGATIONS_ENV`).
    let delegations_env = format!("{:?}", corvid_runtime::ffi_bridge::DELEGATIONS_ENV);
    // The variable that asks the runner to answer `POST /mcp`
    // (`corvid_runtime::ffi_bridge::ASSISTANT_ENV`), and where it is served.
    let assistant_env = format!("{:?}", corvid_runtime::ffi_bridge::ASSISTANT_ENV);
    let mcp_path = format!("{:?}", corvid_runtime::assistant_answers::MCP_PATH);
    let stream_completed = format!("{:?}", corvid_runtime::route_stream_events::COMPLETED);
    let stream_failed = format!("{:?}", corvid_runtime::route_stream_events::FAILED);
    let stream_chunk = format!("{:?}", corvid_runtime::route_stream_events::CHUNK);
    let library_error_source = corvid_runtime::LIBRARY_ERROR_SOURCE;
    let secret_names_source = corvid_runtime::SECRET_NAMES_SOURCE;
    let address_credentials_source = corvid_runtime::ADDRESS_CREDENTIALS_SOURCE;
    let url_component_source = corvid_runtime::URL_COMPONENT_SOURCE;
    format!(
        r#"/// Every line this server writes to its log, and what it passes on from
/// its runners: the password of any address in it replaced, and the value
/// of every variable named like a secret, by the rules `corvid serve`'s log
/// follows (`library_error` and `secret_names`, written here from
/// `corvid_text` when the server is built). A runner has already replaced
/// every secret its own process knows.
macro_rules! say {{
    ($($made:tt)*) => {{
        $crate::log_said(&format!($($made)*))
    }};
}}

/// Each line `stream` holds until it ends, read as text whatever its bytes
/// are. A line that is not UTF-8, as a program Python started may write, is
/// a line like any other: `BufRead::lines` answers it with an error, and a
/// reader that stopped there would lose every line after it.
#[allow(dead_code)]
fn each_line(stream: impl std::io::Read, mut read: impl FnMut(&str)) {{
    use std::io::BufRead;
    let mut stream = std::io::BufReader::new(stream);
    let mut line = Vec::new();
    while matches!(stream.read_until(b'\n', &mut line), Ok(taken) if taken > 0) {{
        read(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']));
        line.clear();
    }}
}}

fn log_said(line: &str) {{
    let line = library_error::address_passwords_redacted(line).unwrap_or_else(|| line.to_string());
    eprintln!("{{}}", environment_secrets_hidden(line));
}}

/// The values of this process's variables whose names say they hold a
/// secret, and the credentials of every address among its variables (a
/// password, and a query value named like a secret, as written and
/// decoded), each at least `secret_names::MIN_SECRET_LEN` characters long,
/// as `corvid_runtime::redact` reads them: longest first, so a secret that
/// holds a shorter one is hidden whole.
fn environment_secrets() -> &'static [String] {{
    static SECRETS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    SECRETS.get_or_init(|| {{
        let mut secrets = Vec::new();
        for (name, value) in std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?))) {{
            if secret_names::name_looks_secret(&name) {{
                secrets.push(value.clone());
            }}
            secrets.extend(address_credentials::address_credentials(&value, &secret_names::name_looks_secret));
        }}
        secrets.retain(|secret| secret.chars().count() >= secret_names::MIN_SECRET_LEN);
        secrets.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        secrets.dedup();
        secrets
    }})
}}

fn environment_secrets_hidden(mut line: String) -> String {{
    for secret in environment_secrets() {{
        if line.contains(secret.as_str()) {{
            line = line.replace(secret.as_str(), library_error::REDACTED);
        }}
    }}
    line
}}

#[allow(dead_code)]
mod library_error {{
{library_error_source}
}}

#[allow(dead_code)]
mod secret_names {{
{secret_names_source}
}}

#[allow(dead_code)]
mod address_credentials {{
{address_credentials_source}
}}

#[allow(dead_code)]
mod url_component {{
{url_component_source}
}}

use axum::extract::State;
use axum::http::{{HeaderValue, Method, Request, StatusCode}};
use axum::middleware::Next;
use axum::response::{{IntoResponse, Response}};
use axum::routing::get;
use axum::middleware;
use axum::Router;
use base64::Engine;
use ed25519_dalek::{{ed25519::signature::Signer, SigningKey}};
use hmac::{{Hmac, Mac}};
use serde::Serialize;
use sha2::Sha256;
use std::io::Read;
use std::process::{{Command, Stdio}};
use std::sync::atomic::{{AtomicU64, AtomicUsize, Ordering}};
use std::sync::{{Arc, Mutex}};
use std::time::{{Duration, Instant, SystemTime, UNIX_EPOCH}};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tower_http::compression::predicate::{{Predicate, SizeAbove}};
use tower_http::compression::CompressionLayer;
use tower_http::trace::TraceLayer;

type HmacSha256 = Hmac<Sha256>;

// The program's handlers, where `corvid build` put them: this path from
// the folder this server's binary is in, so the server finds them from
// whatever directory it is started in.
const HANDLER_BESIDE: &str = "{handler}";
/// The SHA-256 of the route runner this server was built with.
const HANDLER_SHA256: [u8; 32] = {handler_digest};

/// The program's handlers, as `Command::new` takes a program.
struct Handler;
const HANDLER: Handler = Handler;

/// Where the handlers are: beside this server's binary, its links followed.
fn handler_path() -> &'static std::path::Path {{
    static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {{
        let exe = std::env::current_exe().and_then(|exe| exe.canonicalize());
        let beside = match exe.as_ref().ok().and_then(|exe| exe.parent()) {{
            Some(dir) => dir.join(HANDLER_BESIDE),
            None => std::path::PathBuf::from(HANDLER_BESIDE),
        }};
        // `server/../bin/x` reads as `bin/x` where a message names it.
        let mut path = std::path::PathBuf::new();
        for part in beside.components() {{
            match part {{
                std::path::Component::ParentDir if path.file_name().is_some() => {{
                    path.pop();
                }}
                part => path.push(part),
            }}
        }}
        path
    }})
}}

impl AsRef<std::ffi::OsStr> for Handler {{
    fn as_ref(&self) -> &std::ffi::OsStr {{
        handler_path().as_os_str()
    }}
}}
/// The runner's size, modified time and, on Unix, its device and inode:
/// what a file replaced or rewritten changes.
#[derive(PartialEq)]
struct RunnerStamp {{
    len: u64,
    modified: Option<std::time::SystemTime>,
    id: (u64, u64),
}}

fn runner_stamp(meta: &std::fs::Metadata) -> RunnerStamp {{
    #[cfg(unix)]
    let id = {{
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    }};
    #[cfg(not(unix))]
    let id = (0, 0);
    RunnerStamp {{ len: meta.len(), modified: meta.modified().ok(), id }}
}}

/// The runner's stamp when it was last hashed, and whether its SHA-256 then
/// matched the one this server was built with. A refused runner is not
/// hashed again on every request while it stays as it is.
static CHECKED_RUNNER: std::sync::Mutex<Option<(RunnerStamp, bool)>> = std::sync::Mutex::new(None);

/// Hold the runner to the one this server was built with. Its stamp is
/// read each time, and the file is hashed again only when the stamp
/// changed, so a runner replaced while the server runs is never started.
fn checked_runner(refused: &str, after: &str) -> std::io::Result<()> {{
    let stamp = runner_stamp(&std::fs::metadata(handler_path())?);
    let mut checked = CHECKED_RUNNER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let matches = match checked.as_ref() {{
        Some((known, matches)) if *known == stamp => *matches,
        _ => {{
            // Read a piece at a time. The runner is large, and read whole
            // it took as much new memory at every start: more than a small
            // container has, and over a minute to be given on a machine
            // short of free pages, as one is just after a build.
            let found = {{
                use sha2::Digest;
                let mut hasher = Sha256::new();
                std::io::copy(&mut std::fs::File::open(handler_path())?, &mut hasher)?;
                hasher.finalize()
            }};
            let matches = found.as_slice() == HANDLER_SHA256.as_slice();
            *checked = Some((stamp, matches));
            matches
        }}
    }};
    if !matches {{
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{{refused}}: the handlers at `{{}}` are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server`{{after}}",
                handler_path().display()
            ),
        ));
    }}
    Ok(())
}}

/// The command that starts the runner, once it is held to be the one this
/// server was built with. Every start of a runner goes through here.
fn handler_command() -> std::io::Result<Command> {{
    checked_runner("this server cannot run its handlers", " and start it again")?;
    Ok(Command::new(HANDLER))
}}
// The program's routes, in the order its route runner numbers them: method,
// path pattern, whether the answer is a page, and how its body is read
// (`json`, `form`, `action` for an action's input, or empty for none),
// whether it answers a stream, and whether it `requires` a signed-in caller.
// The program's actions follow its routes, each at `POST /actions/<name>`.
const ROUTES: &[(&str, &str, bool, &str, bool, bool)] = &[{routes}];
/// How long each route's request may run, by its position in `ROUTES`.
const ROUTE_LIMITS: &[RequestLimit] = &[{route_limits}];
/// How long a request that belongs to no one route may run: the longest
/// limit the program declares.
const WIDEST_LIMIT: RequestLimit = {widest_limit};
/// What a request past its declared limit is answered with
/// (`corvid_runtime::request_limit`).
const LATE_CODE: &str = {late_code};
const LATE_STATUS: u16 = {late_status};
// The headers each route's provider signs with, by the same position: the
// runner of a `verified` route checks the delivery's signature over its body
// with them, and receives no other header. Empty for any other route.
const WEBHOOK_HEADERS: &[&[&str]] = &[{webhook_headers}];
const VERIFIES_WEBHOOKS: bool = {verifies_webhooks};
const WEBHOOKS_CHECK_ENV: &str = {webhooks_check_env};
const HOLDS_UPLOADS: bool = {holds_uploads};
const HELD_UPLOADS_CHECK_ENV: &str = {held_uploads_check_env};
const KEEPS_UPLOADS: bool = {keeps_uploads};
const KEPT_UPLOADS_CHECK_ENV: &str = {kept_uploads_check_env};
const ROUTE_HEADERS_ENV: &str = {route_headers_env};
const PAGE_FETCH_HEADERS: [&str; 2] = {page_fetch_headers};
const PAGE_FETCH_HEADERS_ENV: &str = {page_fetch_headers_env};
const PAGE_VARY: &str = {page_vary};
// The events a stream route answers with (`corvid_runtime::route_stream_events`).
const STREAM_COMPLETED: &str = {stream_completed};
const STREAM_FAILED: &str = {stream_failed};
const STREAM_CHUNK: &str = {stream_chunk};
// The exit status of a request the route runner refused before its handler
// ran; it printed the 400 body `corvid serve` answers with.
const BAD_REQUEST_EXIT: i32 = {bad_request_exit};
// The exit statuses of a request a route's `requires` refused: no
// signed-in caller (401), or one without the authority (403). The runner
// printed the body `corvid serve` answers with.
const UNAUTHENTICATED_EXIT: i32 = {unauthenticated_exit};
const FORBIDDEN_EXIT: i32 = {forbidden_exit};
// Whether the program declares `identity`, so this server signs people in
// through its runner, and the exit status of an
// answer envelope the runner printed: a sign-in answer, or a route's stop
// on a limit the program declared, answered with that stop's own code.
const SIGNS_IN: bool = {signs_in};
/// Whether the program's `identity` block declares `delegation: up_to`, so
/// a signed-in person can grant an assistant some of their actions at
/// `/__delegations`, as under `corvid serve`.
const GRANTS: bool = {grants};
/// Whether an action has an `assistants:` line, so an assistant reaches the
/// offered actions at `POST /mcp`, as under `corvid serve`.
const ASSISTANTS: bool = {assistants};
/// Whether the runner checks the program's tables before this server
/// listens, as `corvid serve` does.
const CHECKS_TABLES: bool = {checks_tables};
/// Whether the runner checks, before this server listens, that the machine
/// has what the program's Python calls need, as `corvid serve` does.
const CHECKS_PYTHON: bool = {checks_python};
/// The routes this server lists as it starts, in `corvid serve`'s words.
const START_ROUTE_LINES: &[&str] = &[{start_route_lines}];
const PYTHON_CHECK_ENV: &str = {python_check_env};
const ANSWER_EXIT: i32 = {answer_exit};
/// The exit status of a runner that asks this server to run an action for
/// an assistant (`corvid_runtime::ffi_bridge::RUN_ACTION_EXIT`).
const RUN_ACTION_EXIT: i32 = {run_action_exit};
// The start of the route runner's first line on standard error when it
// records its run: the run's id follows, returned in `Corvid-Run`.
const RUN_LINE: &str = {run_line};
// How this server tells its runners it was started with `--dev-sign-in`.
const DEV_SIGN_IN_ENV: &str = {dev_sign_in_env};
/// Where every runner reads the address this server was told to listen on
/// (`corvid_runtime::sign_in::plain_http_here`).
const SERVER_LISTEN_ENV: &str = {server_listen_env};

/// The address this server is told to listen on, as `CORVID_HOST` and
/// `CORVID_PORT` give it.
fn listen_address() -> String {{
    let host = std::env::var("CORVID_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port = std::env::var("CORVID_PORT").unwrap_or_else(|_| "8080".to_string());
    format!("{{host}}:{{port}}")
}}
// The start of the route runner's line on standard error that says its
// answer is complete, with the answer's length.
const ANSWER_LINE: &str = {answer_line};
// The line on the runner's standard error that names an action call's entry
// in the activity store, which this server ends when it stops the run.
const ACTIVITY_LINE: &str = {activity_line};
// What a request larger than the server takes is answered, in the words
// `corvid serve` uses (`corvid_driver::request_limits`).
const BODY_TOO_LARGE: [&str; 2] = [{body_too_large_error}, {body_too_large_detail}];
// The line a route runner writes when it admits a run that answers with a
// receipt (`corvid_runtime::ffi_bridge::ADMITTED_LINE`).
const ADMITTED_LINE: &str = {admitted_line};
// The line before each snapshot of an admitted run's live progress
// (`corvid_runtime::run_receipts::PROGRESS_LINE`).
const PROGRESS_LINE: &str = {progress_line};
const PRIVATE_DIR_ENV: &str = {private_dir_env};
const ACTIVITY_END_ITEMS_ENV: &str = {activity_end_items_env};
const ACTIVITY_END_CALLER_LEFT_ENV: &str = {activity_end_caller_left_env};
const ACTIVITY_ENDED_LINE: &str = {activity_ended_line};
/// What a call's record says when its caller left before it answered.
const CALLER_LEFT_UNANSWERED: &str = {caller_left_unanswered};
// The line on the runner's standard error that says an action's answer is a
// declared error it returned.
const RETURNED_ERROR_LINE: &str = {returned_error_line};
// Written after the status on that line when the error is a returned
// refusal, answered as a refused input: a browser's form is drawn again
// with what was typed, as `corvid serve` draws it.
const RETURNED_REFUSAL_MARK: &str = {returned_refusal_mark};
// The line on the runner's standard error that names the action call whose
// answer this server keeps for its retries, and how it asks the runner to
// keep it.
const KEEP_LINE: &str = {keep_line};
const KEEP_ANSWER_ENV: &str = {keep_answer_env};
/// The program's OpenAPI 3.1 document, made by `corvid_abi::openapi::emit_openapi`
/// from its contract, the document `corvid serve` serves.
const OPENAPI_JSON: &str = {openapi};
/// The contract the build emitted at the source's declared prices, with the
/// plan that priced it (`corvid_abi::contract_cost::ContractPlan`): the
/// runner prices it again with its runtime's prices when the server starts.
const CONTRACT_ASKED: &str = {contract_asked};
const CONTRACT_CHECK_ENV: &str = {contract_check_env};
/// The Application Contract this server serves, priced when it started.
static CONTRACT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
const FORMS_SCRIPT_TAG_ENV: &str = {forms_script_tag_env};
const FORMS_SCRIPT_TAG: &str = {forms_script_tag};
// The form-controls script's tag, passed to the route runner in the
// variable it reads (`corvid_runtime::page_scripts`); empty when the
// program answers that address itself.
const EVENTS_SCRIPT_TAG_ENV: &str = {events_script_tag_env};
const EVENTS_SCRIPT_TAG: &str = {events_script_tag};
// The smaller script for a page whose only controls are quantities, when
// the project built one; empty otherwise.
const QUANTITY_SCRIPT_TAG_ENV: &str = {quantity_script_tag_env};
const QUANTITY_SCRIPT_TAG: &str = {quantity_script_tag};
// What every answer of the person's activity feed is sent with.
const FEED_CACHE_CONTROL: &str = {feed_cache_control};
// A failure's public answer is a fixed sentence (the mapping in
// `corvid_driver::public_failure`, shared with `corvid serve`); the
// handler's own error text goes to this server's log, never a body.
const HANDLER_FAILED_DETAIL: &str = {handler_failed_detail};
const HANDLER_NOT_STARTED_DETAIL: &str = {handler_not_started_detail};
const HANDLER_TIMEOUT_DETAIL: [&str; 2] = [{timeout_before}, {timeout_after}];
// The largest body either Corvid server reads
// (`corvid_driver::request_limits`).
const MAX_REQUEST_BYTES: usize = {body_limit};
/// How much of a body too large to read is still taken, and dropped,
/// before it is answered `413`, and for how long
/// (`corvid_driver::request_limits`).
const REFUSED_BODY_DRAIN_BYTES: usize = {drain_bytes};
const REFUSED_BODY_DRAIN_MILLIS: u64 = {drain_millis};
// Mirrors `corvid-runtime::auth::csrf` (the canonical
// implementation + adversarial tests live there). Inlined here
// so the rendered server stays standalone; the `build_server`
// integration test asserts behavioural equivalence end-to-end.
const CSRF_BINDING_DOMAIN: &[u8] = b"corvid-csrf-v1:";
const CSRF_HEADER: &str = "x-corvid-csrf";
const CSRF_COOKIE: &str = "corvid_csrf";
// Mirrors `corvid-runtime::ops_show` — canonical implementation
// + 5 adversarial tests live there. The rendered server
// produces the signed envelope at `/__ops`; the `corvid ops
// show` CLI verifies it. The pinned DSSE payload type prevents
// signature replay across artifacts (an ABI attestation
// signature cannot be replayed against the ops surface).
const OPS_SHOW_PAYLOAD_TYPE: &str =
    "application/vnd.corvid.ops.show+json; version=1";
static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(1);
static REQUEST_TOTAL: AtomicU64 = AtomicU64::new(0);
static ERROR_TOTAL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
struct AppState {{
    max_requests: Option<u64>,
    /// CSRF server secret. Empty means CSRF enforcement is off
    /// (default; backwards-compatible). Non-empty enables the
    /// double-submit verifier on every state-changing method.
    /// Sourced from `CORVID_CSRF_SECRET` at startup.
    csrf_secret: Arc<Vec<u8>>,
    /// Optional ed25519 signing key for the `/__ops` snapshot.
    /// When `None`, `/__ops` returns 503 (fail-closed: a
    /// snapshot with no signature is exactly what a MITM would
    /// produce, so refuse rather than serve unsigned).
    /// Sourced from `CORVID_OPS_SIGNING_KEY` at startup.
    ops_signing: Option<Arc<OpsSigning>>,
    /// Free-form binary identifier embedded in every signed
    /// `/__ops` snapshot. Operators compare this against the
    /// expected deployed build id. Sourced from
    /// `CORVID_BUILD_ID` at startup; defaults to `unknown`.
    build_id: Arc<String>,
    /// Unix-epoch milliseconds at which this process started.
    started_unix_ms: u64,
    handled_requests: Arc<AtomicU64>,
    shutdown: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}}

#[derive(Clone)]
struct OpsSigning {{
    key: Arc<SigningKey>,
    key_id: Arc<String>,
}}

/// The settings that choose where sign-ins, approvals and held requests
/// are kept, and the runtime's words when neither is given.
const DATA_DIR_ENV: &str = {data_dir_env};
const STATE_ENV: &str = {state_env};
const KEEPS_NOTHING: &str = {keeps_nothing};
const STATE_NOT_DECLARED: &str = {state_not_declared};
/// Settings no server reads any more, each with the line said when it is
/// set (`corvid_runtime::retired_settings`).
const RETIRED_SETTINGS: &[(&str, &str)] = &{retired_settings};
/// What is said above every setting this server cannot start with.
const CANNOT_START: &str = {cannot_start};
/// The settings still read, with a warning as the server starts, that a
/// declaration in the program replaces (`corvid_runtime::retired_settings`).
const RETIRING_SETTINGS: &[(&str, &str)] = &{retiring_settings};
/// Whether this server was built with `corvid build --for-tests`, the only
/// kind that honours a test switch. Its runners carry the same mark.
const BUILT_FOR_TESTS: bool = {built_for_tests};

/// The test switches and the one decision of which a run honours, written
/// here from `corvid_runtime::test_switches` when the server is built.
#[allow(dead_code)]
mod test_switches {{
{test_switches_source}
}}

/// The directory this server made for its own run under
/// `CORVID_SERVE_STATE=memory`, removed when it stops.
static KEPT_NOTHING: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn main() {{
    // `--dev-sign-in` is read from this command alone, and handed to every
    // runner; a value left in the environment never turns the page on. An
    // argument this server does not take stops it, naming it, so a flag
    // typed wrong is never quietly ignored.
    let mut dev_sign_in = false;
    for arg in std::env::args().skip(1) {{
        match arg.as_str() {{
            "--dev-sign-in" => dev_sign_in = true,
            other => {{
                say!("corvid: this server does not take `{{other}}`; the one argument it takes is `--dev-sign-in`, and everything else is set in its environment");
                std::process::exit(2);
            }}
        }}
    }}
    if dev_sign_in {{
        std::env::set_var(DEV_SIGN_IN_ENV, "1");
    }} else {{
        std::env::remove_var(DEV_SIGN_IN_ENV);
    }}
    // Every runner decides the session cookie's `Secure` mark from the
    // address this server listens on, by `corvid serve`'s rule; a value
    // left in the environment never decides it.
    std::env::set_var(SERVER_LISTEN_ENV, listen_address());
    // A test switch is honoured only by a server built for tests: set in a
    // plain one's environment, it is refused by name before anything
    // starts. A server that honours one says so once; its runners decide
    // from their own mark and keep the line to themselves.
    match test_switches::decide(&test_switches::MadeFor::built_server(BUILT_FOR_TESTS)) {{
        Ok(honoured) => honoured.say_line_once(),
        Err(refusal) => {{
            eprintln!("corvid: {{refusal}}");
            std::process::exit(1);
        }}
    }}
    // A slow start says which step it is on (`start_progress`).
    start_progress::begin("checking that its handlers are the ones it was built with");
    // The handlers are checked before anything starts one: a missing file
    // is named, and one another build replaced is never run.
    if let Err(error) = check_handlers() {{
        start_progress::done();
        say!("corvid: {{error}}");
        std::process::exit(1);
    }}
    start_progress::step("settling what it keeps");
    // A refusal at start is said in plain words, never as a debug value.
    // What is kept is settled before any thread starts, so every runner
    // inherits it.
    if let Err(error) = keep_state() {{
        start_progress::done();
        say!("corvid: {{error}}");
        std::process::exit(1);
    }}
    // This server's start, held by this process, so every runner inherits
    // its ID and a call cut off is recorded as stopped (`server_start`).
    start_progress::step("ending the calls of servers that stopped");
    if let Err(error) = server_start::begin() {{
        start_progress::done();
        say!("corvid: {{error}}");
        std::process::exit(1);
    }}
    // The Python check, and then the one runner that holds Python, before
    // any thread starts, so every runner inherits where it is. Both can
    // take seconds, so the server says what it is doing first: a slow
    // start is not taken for a hung one.
    if CHECKS_PYTHON {{
        say!("{{}}", {preparing_python});
    }}
    start_progress::step("checking Python");
    if let Err(error) = check_python() {{
        start_progress::done();
        say!("corvid: {{error}}");
        std::process::exit(1);
    }}
    start_progress::step("starting the runner that holds Python");
    if let Err(error) = python_host::start() {{
        start_progress::done();
        say!("corvid: {{error}}");
        std::process::exit(1);
    }}
    let served = match tokio::runtime::Runtime::new() {{
        Ok(runtime) => runtime.block_on(serve()),
        Err(error) => Err(error),
    }};
    server_start::end();
    remove_kept_nothing();
    if let Err(error) = served {{
        start_progress::done();
        say!("corvid: {{error}}");
        std::process::exit(1);
    }}
}}

/// Read the operator's choice of what this server keeps. With
/// `CORVID_SERVE_STATE=memory`, make a directory only this server's user
/// reads, for this run alone, and hand it to every runner as its data
/// directory. Both settings, or another value, are refused by name.
fn keep_state() -> Result<(), String> {{
    let given = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    let state = given(STATE_ENV);
    match (given(DATA_DIR_ENV), state.as_deref().map(str::trim)) {{
        (_, None) => Ok(()),
        (_, Some(value)) if value != KEEPS_NOTHING => Err(format!(
            "this server cannot start: `{{STATE_ENV}}` is `{{value}}`, and its one value is `{{KEEPS_NOTHING}}`, which keeps sign-ins, approvals and held requests only while this server runs"
        )),
        (Some(_), Some(_)) => Err(format!(
            "this server cannot start: `{{DATA_DIR_ENV}}` and `{{STATE_ENV}}={{KEEPS_NOTHING}}` are both set, and they say opposite things; set `{{DATA_DIR_ENV}}` to keep sign-ins, approvals and held requests, or `{{STATE_ENV}}={{KEEPS_NOTHING}}` to keep them only while this server runs"
        )),
        (None, Some(_)) => {{
            let name = std::env::current_exe()
                .ok()
                .and_then(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "server".to_string());
            let dir = std::env::temp_dir().join(format!("corvid-{{name}}-{{}}", std::process::id()));
            // Changed on Unix alone, so elsewhere the compiler would warn the
            // program's author about it.
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {{
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }}
            // `create`, not `create_all`: a path someone made first is refused.
            builder
                .create(&dir)
                .map_err(|error| format!("this server cannot start: it could not make the directory it keeps this run's sign-ins in, `{{}}`: {{error}}", dir.display()))?;
            // Made private by the runtime's one rule, through the runner:
            // on Windows an access list for this server's user only.
            let made_private = handler_command().and_then(|mut command| command.env(PRIVATE_DIR_ENV, &dir).stdin(Stdio::null()).output());
            let refused = match made_private {{
                Ok(out) if out.status.success() => None,
                Ok(out) => Some(String::from_utf8_lossy(&out.stderr).trim().to_string()),
                Err(error) => Some(format!("its handlers did not start: {{error}}")),
            }};
            if let Some(why) = refused {{
                let _ = std::fs::remove_dir_all(&dir);
                return Err(format!("this server cannot start: it could not make the directory it keeps this run's sign-ins in, `{{}}`, private: {{why}}", dir.display()));
            }}
            std::env::set_var(DATA_DIR_ENV, &dir);
            let _ = KEPT_NOTHING.set(dir);
            Ok(())
        }}
    }}
}}

/// Remove the directory made for this run, if one was.
fn remove_kept_nothing() {{
    if let Some(dir) = KEPT_NOTHING.get() {{
        let _ = std::fs::remove_dir_all(dir);
    }}
}}

/// The stop signals, listened for from before the server says it is
/// listening. Listened for later, a stop sent as soon as the server is
/// ready would meet the default action, which ends the process mid-request
/// and, for a server that keeps nothing, without removing its directory.
#[cfg(unix)]
struct StopSignals {{
    interrupt: Option<tokio::signal::unix::Signal>,
    terminate: Option<tokio::signal::unix::Signal>,
}}
#[cfg(not(unix))]
struct StopSignals;

/// The stop signals to listen for: an interruption and the termination
/// signal a service manager sends, whatever the server keeps, as
/// `corvid serve` listens for them.
fn stop_signals() -> Option<StopSignals> {{
    #[cfg(unix)]
    {{
        use tokio::signal::unix::{{signal, SignalKind}};
        Some(StopSignals {{ interrupt: signal(SignalKind::interrupt()).ok(), terminate: signal(SignalKind::terminate()).ok() }})
    }}
    #[cfg(not(unix))]
    {{
        Some(StopSignals)
    }}
}}

/// One stop signal, or never when it could not be listened for.
#[cfg(unix)]
async fn received(signal: &mut Option<tokio::signal::unix::Signal>) {{
    match signal {{
        Some(signal) => {{
            signal.recv().await;
        }}
        None => std::future::pending::<()>().await,
    }}
}}

/// Resolves when the operator stops the server (Ctrl-C, or SIGTERM where
/// there is one), so it finishes the requests in flight before it stops,
/// as `corvid serve` does, and a server that keeps nothing removes its
/// directory.
async fn stop_asked(signals: Option<StopSignals>) {{
    let Some(signals) = signals else {{
        return std::future::pending::<()>().await;
    }};
    #[cfg(unix)]
    {{
        let StopSignals {{ mut interrupt, mut terminate }} = signals;
        if interrupt.is_none() {{
            tokio::select! {{
                _ = tokio::signal::ctrl_c() => {{}}
                _ = received(&mut terminate) => {{}}
            }}
        }} else {{
            tokio::select! {{
                _ = received(&mut interrupt) => {{}}
                _ = received(&mut terminate) => {{}}
            }}
        }}
    }}
    #[cfg(not(unix))]
    {{
        let StopSignals = signals;
        let _ = tokio::signal::ctrl_c().await;
    }}
    // Requests in flight are finished, within the deadline `corvid serve`
    // gives them; one still open after it, such as a page's event stream,
    // does not keep the server running.
    say!("corvid server: {draining}");
    std::thread::spawn(|| {{
        std::thread::sleep(Duration::from_secs({drain_seconds}));
        say!("corvid server: {deadline_passed}");
        server_start::end();
        remove_kept_nothing();
        std::process::exit(0);
    }});
}}

/// The line `corvid serve` prints about what it keeps, in the runtime's
/// words, asked of a runner. Printed only when a directory is in force:
/// without one, a built server keeps nothing between requests.
fn print_start_lines() {{
    // The runner says where model answers come from, and what this server
    // keeps when it has a directory for it.
    if let Ok(out) = handler_command().and_then(|mut command| command.env("CORVID_KEPT_STATE_LINE", "1").stdin(Stdio::null()).output()) {{
        if out.status.success() {{
            print!("{{}}", String::from_utf8_lossy(&out.stdout));
        }}
        pass_on(&String::from_utf8_lossy(&out.stderr));
    }}
}}

async fn serve() -> std::io::Result<()> {{
    start_progress::step("checking its settings and tables");
    validate_runtime_config()?;
    // A setting still read for now, which a declaration in the program
    // replaces, is named once as the server starts.
    for (name, line) in RETIRING_SETTINGS {{
        if std::env::var(name).is_ok_and(|value| !value.trim().is_empty()) {{
            say!("warning: {{line}}");
        }}
    }}
    check_tables()?;
    check_webhooks()?;
    check_held_uploads()?;
    check_kept_uploads()?;
    price_contract()?;{live_start}
    start_progress::step("opening its port");
    // A port already taken names the address, in `corvid serve`'s words.
    let address = listen_address();
    let listener = TcpListener::bind(&address)
        .await
        .map_err(|error| std::io::Error::new(error.kind(), format!("bind {{address}}: {{error}}")))?;
    let addr = listener.local_addr()?;
    let dev_sign_in = dev_sign_in_check(&address, &addr.to_string())?;
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let started_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let state = AppState {{
        max_requests: max_requests(),
        csrf_secret: Arc::new(csrf_secret()),
        ops_signing: load_ops_signing()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?,
        build_id: Arc::new(build_id()),
        started_unix_ms,
        handled_requests: Arc::new(AtomicU64::new(0)),
        shutdown: Arc::new(Mutex::new(Some(shutdown_tx))),
    }};
    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/metrics", get(metrics))
        .route("/__ops", get(ops_show))
        .route("/openapi.json", get(openapi_document))
        .route("/.well-known/corvid", get(contract_document)){look_route}{icon_route}{forms_route}{forms_imports_routes}{fixed_script_routes}{events_script_route}{favicon_route}{asset_routes}{stream_route}{live_routes}{runs_routes}
        .fallback(handle_app)
        .method_not_allowed_fallback(fixed_path_refused)
        .layer(middleware::from_fn_with_state(state.clone(), backend_middleware))
        .layer(middleware::from_fn(browser_pages))
        .layer(middleware::from_fn(decide_answer_headers))
        .layer(CompressionLayer::new().compress_when(SizeAbove::new(answer_headers::SMALLEST_COMPRESSED).and(compresses_answer)))
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    // Listened for before the server says it is listening, so a stop sent
    // the moment it is ready is heard.
    let stop_signals = stop_signals();
    start_progress::done();
    println!("listening: http://{{addr}}");
    print_start_lines();
    for line in START_ROUTE_LINES {{
        println!("{{line}}");
    }}
    for line in SIGN_IN_NOTES.get().into_iter().flatten() {{
        println!("{{line}}");
    }}
    if let Some(line) = dev_sign_in {{
        println!("{{line}}");
    }}
    axum::serve(listener, app)
        .with_graceful_shutdown(async {{
            tokio::select! {{
                _ = shutdown_rx => {{}}
                _ = stop_asked(stop_signals) => {{}}
            }}{live_shutdown}
        }})
        .await
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, err.to_string()))?;
    Ok(())
}}

/// Under `--dev-sign-in`, whether this server may serve the development
/// sign-in page: its runner decides by `corvid serve`'s rule
/// (`corvid_runtime::sign_in::dev::refusal`), for the address it was told
/// to listen on, before anything is served. The warning to say as it
/// starts, when it may.
fn dev_sign_in_check(listen: &str, bound: &str) -> std::io::Result<Option<String>> {{
    if std::env::var(DEV_SIGN_IN_ENV).ok().as_deref() != Some("1") {{
        return Ok(None);
    }}
    if !SIGNS_IN {{
        return Ok(Some("corvid server: `--dev-sign-in` has nothing to do: this program declares no `identity` block".to_string()));
    }}
    let out = handler_command().and_then(|mut command| command
        .env("CORVID_DEV_SIGN_IN_CHECK", "1")
        .env("CORVID_DEV_SIGN_IN_LISTEN", listen)
        .env("CORVID_DEV_SIGN_IN_BOUND", bound)
        .stdin(Stdio::null())
        .output())?;
    if !out.status.success() {{
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }}
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok((!said.is_empty()).then(|| format!("corvid server: {{said}}")))
}}

/// A fixed file, answered by `corvid serve`'s rule (`asset_cache`): its
/// tag, `304` for a copy the browser holds, and how long it may be kept.
fn fixed_file(query: Option<String>, headers: &axum::http::HeaderMap, digest: &str, versioned: bool, mime: &'static str, body: &'static [u8]) -> Response {{
    let held: Vec<&str> = headers.get_all(axum::http::header::IF_NONE_MATCH).iter().filter_map(|value| value.to_str().ok()).collect();
    let answer = asset_cache::answer(digest, versioned, query.as_deref(), &held);
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut response = if answer.sends_body {{ (status, [(axum::http::header::CONTENT_TYPE, mime)], body).into_response() }} else {{ status.into_response() }};
    if let Some(etag) = answer.etag.and_then(|etag| HeaderValue::from_str(&etag).ok()) {{
        response.headers_mut().insert(axum::http::header::ETAG, etag);
    }}
    response.headers_mut().insert(axum::http::header::CACHE_CONTROL, HeaderValue::from_static(answer.cache_control));
    response.extensions_mut().insert(FixedFile);
    response
}}

/// `GET /openapi.json`: the program's API, described as `corvid serve`
/// describes it.
async fn openapi_document() -> Response {{
    ([(axum::http::header::CONTENT_TYPE, "application/json")], OPENAPI_JSON).into_response()
}}

/// `GET /.well-known/corvid`: the Application Contract, priced as
/// `corvid serve` prices the one it serves.
async fn contract_document() -> Response {{
    let contract = CONTRACT.get().map(String::as_str).unwrap_or_default();
    ([(axum::http::header::CONTENT_TYPE, "application/json")], contract.to_string()).into_response()
}}

/// Asks the runner for the contract this server serves, priced with its
/// runtime's prices and default model (`corvid_runtime`'s contract check).
/// A contract that cannot be priced stops the server, naming why: it never
/// serves prices it would not charge.
fn price_contract() -> std::io::Result<()> {{
    use std::io::Write;
    let mut child = handler_command().and_then(|mut command| command
        .env(CONTRACT_CHECK_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn())?;
    if let Some(mut input) = child.stdin.take() {{
        input.write_all(CONTRACT_ASKED.as_bytes())?;
    }}
    let out = child.wait_with_output()?;
    if out.status.success() {{
        let _ = CONTRACT.set(String::from_utf8_lossy(&out.stdout).trim_end().to_string());
        return Ok(());
    }}
    say!("{{}}", String::from_utf8_lossy(&out.stderr).trim_end());
    std::process::exit(1);
}}

/// The route that read a request's form, by its position in `ROUTES`,
/// carried on the response for [`browser_pages`], so a refused form can be
/// drawn again holding what was typed.
#[derive(Clone)]
struct AnsweredFormRoute(usize);

/// The action a request called, and whether its answer is a declared error
/// the action returned, carried on the response for [`browser_pages`].
#[derive(Clone)]
struct AnsweredAction {{
    name: String,
    returned_error: bool,
}}

/// Marks an action request the live socket made for a page's `call`
/// frame. It is set only by this server, never by a header a client sends.
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct LiveCall;

/// Marks an action request this server makes for an assistant, at its
/// runner's word, from `POST /mcp` or a person's confirmation: the
/// confirmation a call is held under in place of running, or the one it
/// runs under. It is set only by this server, never by a header a client
/// sends.
#[derive(Clone, Default)]
#[allow(dead_code)]
struct AssistantCall {{
    hold: Option<String>,
    confirmed: Option<serde_json::Value>,
    /// What the assistant said about its call, as the runner read it.
    said: Option<String>,
}}

/// Marks an answer that refused the caller (no session, or too little
/// authority), which an assistant's call is answered with as it is, as
/// under `corvid serve`.
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct CallerRefused;

/// Read a request's body to keep, no further than one byte past the
/// largest body this server reads, and hand the request on with the same
/// bytes in the same order. A body past that limit, or one that fails to
/// arrive, is not kept, and the route answers it as it would have.
async fn keep_body(request: Request<axum::body::Body>) -> (Request<axum::body::Body>, Option<String>) {{
    use tokio_stream::StreamExt;
    let (parts, body) = request.into_parts();
    let mut stream = body.into_data_stream();
    let mut read: Vec<axum::body::Bytes> = Vec::new();
    let mut length = 0;
    let mut whole = false;
    while length <= MAX_REQUEST_BYTES {{
        match stream.next().await {{
            Some(Ok(chunk)) => {{
                length += chunk.len();
                read.push(chunk);
            }}
            Some(Err(error)) => {{
                let rest = tokio_stream::iter(read.into_iter().map(Ok).chain(std::iter::once(Err(error))));
                return (Request::from_parts(parts, axum::body::Body::from_stream(rest)), None);
            }}
            None => {{
                whole = true;
                break;
            }}
        }}
    }}
    let kept = whole.then(|| String::from_utf8(read.concat()).ok()).flatten();
    let body = tokio_stream::iter(read.into_iter().map(Ok::<_, axum::Error>)).chain(stream);
    (Request::from_parts(parts, axum::body::Body::from_stream(body)), kept)
}}

/// A browser's answer as the runner prints it
/// (`corvid_runtime::browser_answers::BrowserAnswer`).
#[derive(serde::Deserialize)]
struct BrowserEnvelope {{
    status: u16,
    location: Option<String>,
    page: Option<String>,
}}

/// A person's browser is answered with a page, as under `corvid serve`: a
/// failure as a small page saying what the JSON said, where to sign in when
/// nobody is signed in, for a form posted to an action, the way back or
/// what happened, and for a route's form that waits for approval, where it
/// stands. This server holds no page of its own: it asks the
/// runner, which answers from `corvid_runtime::browser_answers`, and sends
/// its own answer unchanged when the runner says to or cannot be asked.
/// Only a request that lists `text/html` and did not simply succeed starts
/// that second run.
async fn browser_pages(request: Request<axum::body::Body>, next: Next) -> Response {{
    // A first look only; the runner decides whether a page was asked for.
    let lists_html = request.headers().get_all("accept").iter().filter_map(|value| value.to_str().ok()).any(|value| value.contains("text/html"));
    if ROUTES.is_empty() || !lists_html {{
        return next.run(request).await;
    }}
    // Read whole before the answer is awaited, so no borrow of the request
    // is held across it.
    let (method, path, asked_path, accept, content_type, referer, host) = {{
        let first = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
        // A header sent more than once is not read, as `corvid serve` reads
        // the two that say where the request came from.
        let only = |name: &str| {{
            let mut values = request.headers().get_all(name).iter();
            let value = values.next()?.to_str().ok()?;
            values.next().is_none().then(|| value.to_string())
        }};
        (request.method().as_str().to_string(), request.uri().path().to_string(), request.uri().path_and_query().map_or_else(|| request.uri().path().to_string(), |p| p.as_str().to_string()), first("accept"), first("content-type"), only("referer"), only("host"))
    }};
    // A browser's form posted to an action or a route is kept, so a refused
    // one can be drawn again holding what was typed, as `corvid serve`
    // draws it.
    let is_form = content_type.as_deref().is_some_and(|value| value.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("application/x-www-form-urlencoded"));
    let (request, posted) = if method == "POST" && is_form {{
        keep_body(request).await
    }} else {{
        (request, None)
    }};
    let response = next.run(request).await;
    let status = response.status().as_u16();
    let action = response.extensions().get::<AnsweredAction>().cloned();
    let form_route = response.extensions().get::<AnsweredFormRoute>().map(|route| route.0);
    // A route's form that waits for approval is shown the page an action's
    // form is, so its `202` is asked about too.
    let route_form_waits = status == 202 && form_route.is_some() && is_form;
    if action.is_none() && status < 400 && !route_form_waits {{
        return response;
    }}
    let (parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {{
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }};
    let request_id = parts.headers.get(answer_headers::REQUEST_ID).and_then(|value| value.to_str().ok()).unwrap_or("").to_string();
    let answer_content_type = parts.headers.get(axum::http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).map(str::to_string);
    let asked = serde_json::json!({{
        "method": method,
        // With its query: the page to return to once signed in.
        "path": asked_path,
        "accept": accept,
        "content_type": content_type,
        "referer": referer,
        "host": host,
        "status": status,
        "answer_content_type": answer_content_type,
        "body": String::from_utf8_lossy(&bytes),
        "action": action.as_ref().map(|action| action.name.as_str()),
        "returned_error": action.as_ref().is_some_and(|action| action.returned_error),
        "posted": posted,
        "form_route": form_route,
    }});
    let payload = format!("{{asked}}\n").into_bytes();
    let output = match tokio::task::spawn_blocking(move || run_handler(WIDEST_LIMIT, Run::Browser(payload))).await {{
        Ok(output) => output,
        Err(err) => Err(HandlerError::Spawn(err.to_string())),
    }};
    let answer = match output {{
        Ok(out) if out.code == Some(ANSWER_EXIT) => serde_json::from_str::<BrowserEnvelope>(out.stdout.trim()).map(Some).map_err(|error| error.to_string()),
        Ok(out) if out.status_success => Ok(None),
        Ok(out) => Err(out.failure()),
        Err(HandlerError::TimedOut {{ .. }}) => Err("the runner did not answer in time".to_string()),
        Err(HandlerError::CallerLeft(_)) => Err("the caller left before the runner answered".to_string()),
        Err(HandlerError::Spawn(err)) => Err(err),
    }};
    let answer = match answer {{
        Ok(Some(answer)) => answer,
        Ok(None) => return Response::from_parts(parts, axum::body::Body::from(bytes)),
        Err(reason) => {{
            // The answer the request already had is still true; it is sent,
            // and the operator is told why no page was.
            log_failure(&request_id, &method, &path, "browser_answer_failed", &reason);
            return Response::from_parts(parts, axum::body::Body::from(bytes));
        }}
    }};
    let status = StatusCode::from_u16(answer.status).unwrap_or(parts.status);
    // The request's line in the log names the first answer's status; when
    // the browser is sent another (back to its page, or to sign in), the
    // log says that too.
    if status != parts.status {{
        say!("{{{{\"event\":\"corvid.server.browser_answer\",\"request_id\":{{}},\"status\":{{}}}}}}", json_string(&request_id), status.as_u16());
    }}
    let mut response = match answer.page {{
        Some(page) => (status, axum::response::Html(page)).into_response(),
        None => status.into_response(),
    }};
    // What the first answer carried besides its body (the request's id, the
    // run it names, a cookie) stays.
    for (name, value) in &parts.headers {{
        if name != axum::http::header::CONTENT_TYPE && name != axum::http::header::CONTENT_LENGTH {{
            response.headers_mut().append(name.clone(), value.clone());
        }}
    }}
    if let Some(location) = answer.location.and_then(|location| HeaderValue::from_str(&location).ok()) {{
        response.headers_mut().insert(axum::http::header::LOCATION, location);
    }}
    response
}}

async fn backend_middleware(
    State(state): State<AppState>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {{
    let started = Instant::now();
    let request_id = request_id();
    let method = request.method().as_str().to_string();
    let path = request.uri().path().to_string();
    // Who may call a route is its own `requires`, checked by the runner
    // against a real session or grant. No setting closes the whole server:
    // one that did checked nothing (`corvid_runtime::retired_settings`).
    // A program with routes is checked by its routes' own policies, as under
    // `corvid serve`; this token check guards only a
    // program served by its entry agent.
    if ROUTES.is_empty() && !state.csrf_secret.is_empty() {{
        if let Err(reason) = verify_csrf(&method, request.headers(), &state.csrf_secret) {{
            return error_response(
                state,
                403,
                &method,
                &path,
                "csrf_violation",
                reason,
                request_id,
                started,
            );
        }}
    }}
    // No cross-origin policy is sent: Corvid source declares none, and a
    // cross-origin policy is declared in source or it is absent, as under
    // `corvid serve` (`a_built_server_opens_no_cross_origin_access`).
    next.run(request).await
}}

async fn healthz(State(state): State<AppState>, request: Request<axum::body::Body>) -> Response {{
    complete(
        state,
        "GET",
        request.uri().path(),
        200,
        "",
        String::new(),
        request_id(),
        Instant::now(),
    )
}}

/// Ready means the stores a request needs answer, as under `corvid
/// serve`: the runner checks them (`corvid_runtime::readiness`), and a
/// store that does not answer is a 503 with serve's body, its reason
/// logged. `/healthz` says only that the process is up.
async fn readyz(State(state): State<AppState>, request: Request<axum::body::Body>) -> Response {{
    let started = Instant::now();
    let checked = tokio::task::spawn_blocking(|| handler_command().and_then(|mut command| command.env({ready_check_env}, "1").stdin(Stdio::null()).output())).await;
    let problem = match checked {{
        Ok(Ok(out)) if out.status.success() => {{
            // What the runner said while answering (a trace it could not
            // remove) reaches the log, not only a failure's reason.
            pass_on(&String::from_utf8_lossy(&out.stderr));
            None
        }}
        Ok(Ok(out)) => Some(String::from_utf8_lossy(&out.stderr).trim().trim_start_matches("corvid: ").to_string()),
        Ok(Err(error)) => Some(format!("its handlers did not start: {{error}}")),
        Err(error) => Some(format!("the check did not finish: {{error}}")),
    }};
    let (status, content_type, body) = match problem {{
        None => (200, "", String::new()),
        Some(why) => {{
            say!("corvid server: not ready: {{why}}");
            (503, "application/json", {not_ready_body}.to_string())
        }}
    }};
    complete(state, "GET", request.uri().path(), status, content_type, body, request_id(), started)
}}

async fn metrics(State(state): State<AppState>, request: Request<axum::body::Body>) -> Response {{
    let body = format!(
        "{{{{\"request_total\":{{}},\"error_total\":{{}},\"runtime\":\"corvid-server\"}}}}",
        REQUEST_TOTAL.load(Ordering::Relaxed),
        ERROR_TOTAL.load(Ordering::Relaxed)
    );
    complete(
        state,
        "GET",
        request.uri().path(),
        200,
        "application/json",
        body,
        request_id(),
        Instant::now(),
    )
}}

async fn ops_show(
    State(state): State<AppState>,
    request: Request<axum::body::Body>,
) -> Response {{
    let request_id = request_id();
    let started = Instant::now();
    // Fail closed: no signing key configured -> no /__ops
    // surface. A snapshot with no signature is exactly what a
    // MITM would produce, so refuse rather than serve unsigned.
    let signing = match state.ops_signing.as_ref() {{
        Some(s) => s.clone(),
        None => {{
            return error_response(
                state,
                503,
                "GET",
                request.uri().path(),
                "ops_signing_not_configured",
                "CORVID_OPS_SIGNING_KEY is not set; /__ops refuses to serve unsigned snapshots",
                request_id,
                started,
            );
        }}
    }};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let snapshot = OpsShowSnapshot {{
        build_id: state.build_id.as_str().to_string(),
        started_unix_ms: state.started_unix_ms,
        generated_unix_ms: now,
        request_count: REQUEST_TOTAL.load(Ordering::Relaxed),
        claim_manifest_ids: claim_manifest_ids(),
    }};
    let payload = match serde_json::to_vec(&snapshot) {{
        Ok(bytes) => bytes,
        Err(err) => {{
            return error_response(
                state,
                500,
                "GET",
                request.uri().path(),
                "ops_snapshot_serialise_failed",
                {{
                    log_failure(&request_id, "GET", request.uri().path(), "ops_snapshot_serialise_failed", &err.to_string());
                    "the operations snapshot could not be encoded; the server log has the details"
                }},
                request_id,
                started,
            );
        }}
    }};
    let envelope = sign_dsse(&payload, OPS_SHOW_PAYLOAD_TYPE, &signing.key, &signing.key_id);
    let body = match serde_json::to_string(&envelope) {{
        Ok(s) => s,
        Err(err) => {{
            return error_response(
                state,
                500,
                "GET",
                request.uri().path(),
                "ops_envelope_serialise_failed",
                {{
                    log_failure(&request_id, "GET", request.uri().path(), "ops_envelope_serialise_failed", &err.to_string());
                    "the operations envelope could not be encoded; the server log has the details"
                }},
                request_id,
                started,
            );
        }}
    }};
    complete(
        state,
        "GET",
        request.uri().path(),
        200,
        "application/json",
        body,
        request_id,
        started,
    )
}}

#[derive(Serialize)]
struct OpsShowSnapshot {{
    build_id: String,
    started_unix_ms: u64,
    generated_unix_ms: u64,
    request_count: u64,
    #[serde(default)]
    claim_manifest_ids: Vec<String>,
}}

#[derive(Serialize)]
struct DsseEnvelope {{
    #[serde(rename = "payloadType")]
    payload_type: String,
    payload: String,
    signatures: Vec<DsseSignature>,
}}

#[derive(Serialize)]
struct DsseSignature {{
    keyid: String,
    sig: String,
}}

fn sign_dsse(
    payload: &[u8],
    payload_type: &str,
    key: &SigningKey,
    key_id: &str,
) -> DsseEnvelope {{
    let pae = dsse_pae(payload_type, payload);
    let sig = key.sign(&pae);
    let b64 = base64::engine::general_purpose::STANDARD;
    DsseEnvelope {{
        payload_type: payload_type.to_string(),
        payload: b64.encode(payload),
        signatures: vec![DsseSignature {{
            keyid: key_id.to_string(),
            sig: b64.encode(sig.to_bytes()),
        }}],
    }}
}}

fn dsse_pae(payload_type: &str, payload: &[u8]) -> Vec<u8> {{
    // DSSEv1 PAE: `DSSEv1 SP LEN(type) SP type SP LEN(payload)
    // SP payload`. Mirrors corvid-abi::signing::pae byte-for-
    // byte; the build_server integration test asserts the
    // CLI-side verifier accepts the rendered server's output.
    let mut out = Vec::with_capacity(payload.len() + payload_type.len() + 32);
    out.extend_from_slice(b"DSSEv1 ");
    out.extend_from_slice(payload_type.len().to_string().as_bytes());
    out.push(b' ');
    out.extend_from_slice(payload_type.as_bytes());
    out.push(b' ');
    out.extend_from_slice(payload.len().to_string().as_bytes());
    out.push(b' ');
    out.extend_from_slice(payload);
    out
}}

fn claim_manifest_ids() -> Vec<String> {{
    // Reserved for future wiring: the rendered binary should
    // emit the claim ids its embedded ABI attestation asserts.
    // For v1.0 the snapshot ships an empty list so the verifier
    // still passes; operators compare `build_id` instead. The
    // claim-id wiring is filed as a sibling launch-readiness
    // (the cdylib-side claim infrastructure already ships; the
    // rendered axum binary does not yet embed it).
    Vec::new()
}}

async fn handle_app(
    State(state): State<AppState>,
    method: Method,
    request: Request<axum::body::Body>,
) -> Response {{
    let started = Instant::now();
    let request_id = request_id();
    let method_text = method.as_str().to_string();
    let path = request.uri().path().to_string();
    let content_length = request
        .headers()
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.parse::<usize>().ok())
        .unwrap_or(0);
    // An upload route's body is bounded by its own `@upload` limit, which
    // its reader enforces as the body arrives, as under `corvid serve`.
    let to_an_upload = || match_route(&path).into_iter().any(|(index, _)| ROUTES[index].0 == method.as_str() && ROUTES[index].3 == "upload");
    if content_length > MAX_REQUEST_BYTES && !to_an_upload() {{
        if content_length <= REFUSED_BODY_DRAIN_BYTES {{
            drain(request.into_body().into_data_stream(), 0).await;
        }}
        return error_response(
            state,
            413,
            &method_text,
            &path,
            BODY_TOO_LARGE[0],
            BODY_TOO_LARGE[1],
            request_id,
            started,
        );
    }}
    // A program with routes is served by them: the request is matched to
    // one, and its route runner gets the route, the path's segments and the
    // query in its environment and the body on its standard input. As under `corvid serve`, a path no route
    // declares is a 404 whatever its method, and only then is a method the
    // path does not declare a 405.
    let query = request.uri().query().unwrap_or("").to_string();
    // The program's sign-in routes, answered by its runner as `corvid
    // serve` answers them.
    if SIGNS_IN {{
        if let Some((route, provider, allowed)) = sign_in_route(&path) {{
            if !allowed.contains(&method) {{
                let names: Vec<&str> = allowed.iter().map(Method::as_str).collect();
                return method_not_allowed(state, &method_text, &path, &names, request_id, started);
            }}
            // Built whole before the answer is awaited, so no borrow of the
            // request is held across it.
            let mut sign_in = {{
                let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
                serde_json::json!({{
                    "route": route,
                    "provider": provider,
                    "method": method_text,
                    "query_string": query,
                    "host": header("host"),
                    "origin": header("origin"),
                    "cookie": header("cookie"),
                }})
            }};
            // The form posted to the development sign-in page.
            if route == "dev" && method == Method::POST {{
                match read_body(request.into_body()).await {{
                    Ok(bytes) => sign_in["body"] = serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned()),
                    Err(_) => return error_response(state, 413, &method_text, &path, BODY_TOO_LARGE[0], BODY_TOO_LARGE[1], request_id, started),
                }}
            }}
            let payload = format!("{{sign_in}}\n").into_bytes();
            return runner_answer(state, method_text, path, request_id, started, Run::SignIn(payload), false).await;
        }}
    }}
    // The approvals a reviewer lists, reads and decides, answered by the
    // runner from the code `corvid serve` answers them with. `corvid serve`
    // answers them for every program, one that holds nothing for approval
    // included, so this server hands them over whenever it has a runner.
    if !ROUTES.is_empty() {{
        if let Some((action, id, allowed)) = approvals_route(&path) {{
            if method != allowed {{
                return method_not_allowed(state, &method_text, &path, &[allowed.as_str()], request_id, started);
            }}
            let mut asked = {{
                let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
                let form = header("content-type").is_some_and(|value| value.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("application/x-www-form-urlencoded"));
                serde_json::json!({{
                    "action": action,
                    "id": id,
                    "accept": header("accept"),
                    "form": form,
                    "cookie": header("cookie"),
                    "csrf_header": header("x-csrf-token"),
                }})
            }};
            let form = asked["form"].as_bool().unwrap_or(false);
            // A form from the reviewer's page carries its CSRF token in its
            // text, which the runner reads it from.
            if form {{
                match read_body(request.into_body()).await {{
                    Ok(bytes) => asked["form_body"] = serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned()),
                    Err(_) => return error_response(state, 413, &method_text, &path, BODY_TOO_LARGE[0], BODY_TOO_LARGE[1], request_id, started),
                }}
            }}
            let payload = format!("{{asked}}\n").into_bytes();
            return runner_answer(state, method_text, path, request_id, started, Run::Approvals(payload), true).await;
        }}
    }}
    // The grants a person makes, lists and revokes, answered by the runner
    // from the code `corvid serve` answers them with. Like `corvid serve`,
    // this server has them only when the source declares the cap.
    if GRANTS {{
        if let Some((one, id)) = delegations_route(&path) {{
            let asked = match (one, &method) {{
                (false, &Method::GET) => "list",
                (false, &Method::POST) => "create",
                (true, &Method::DELETE) => "revoke",
                (false, _) => return method_not_allowed(state, &method_text, &path, &[Method::GET.as_str(), Method::POST.as_str()], request_id, started),
                (true, _) => return method_not_allowed(state, &method_text, &path, &[Method::DELETE.as_str()], request_id, started),
            }};
            let asked = {{
                let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
                serde_json::json!({{
                    "action": asked,
                    "id": id,
                    "cookie": header("cookie"),
                    "csrf_header": header("x-csrf-token"),
                }})
            }};
            // The body follows the request's line, as it arrived.
            let mut payload = format!("{{asked}}\n").into_bytes();
            match read_body(request.into_body()).await {{
                Ok(bytes) => payload.extend_from_slice(&bytes),
                Err(_) => return error_response(state, 413, &method_text, &path, BODY_TOO_LARGE[0], BODY_TOO_LARGE[1], request_id, started),
            }}
            return runner_answer(state, method_text, path, request_id, started, Run::Delegations(payload), true).await;
        }}
    }}
    // The assistant endpoint, answered by the runner with the replies
    // `corvid serve` gives, for the person whose session or grant it is.
    if ASSISTANTS && path == {mcp_path} {{
        if method != Method::POST {{
            return method_not_allowed(state, &method_text, &path, &[Method::POST.as_str()], request_id, started);
        }}
        let asked = {{
            let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
            serde_json::json!({{
                "cookie": header("cookie"),
                "csrf_header": header("x-csrf-token"),
                "bearer": grant_bearer(request.headers()),
            }})
        }};
        // An action the runner asks to run is called with the caller's own
        // credentials, and nothing else the request sent.
        let mut credentials = axum::http::HeaderMap::new();
        for name in ["cookie", "x-csrf-token", "authorization"] {{
            for value in request.headers().get_all(name) {{
                credentials.append(name, value.clone());
            }}
        }}
        // The body follows the request's line, as it arrived.
        let mut payload = format!("{{asked}}\n").into_bytes();
        match read_body(request.into_body()).await {{
            Ok(bytes) => payload.extend_from_slice(&bytes),
            Err(_) => return error_response(state, 413, &method_text, &path, BODY_TOO_LARGE[0], BODY_TOO_LARGE[1], request_id, started),
        }}
        return assistant_answer(state, method_text, path, request_id, started, payload, credentials).await;
    }}
    // The person decides their assistant's held call, with their session
    // alone, as under `corvid serve`.
    if ASSISTANTS {{
        if let Some((id, confirm)) = confirmation_route(&path) {{
            if method != Method::POST {{
                return method_not_allowed(state, &method_text, &path, &[Method::POST.as_str()], request_id, started);
            }}
            let asked = {{
                let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
                serde_json::json!({{
                    "decide": {{ "id": id, "confirm": confirm }},
                    "cookie": header("cookie"),
                    "csrf_header": header("x-csrf-token"),
                }})
            }};
            let mut credentials = axum::http::HeaderMap::new();
            for name in ["cookie", "x-csrf-token"] {{
                for value in request.headers().get_all(name) {{
                    credentials.append(name, value.clone());
                }}
            }}
            let payload = format!("{{asked}}\n").into_bytes();
            return assistant_answer(state, method_text, path, request_id, started, payload, credentials).await;
        }}
    }}
    // The signed-in person's record of what their actions did, answered by
    // the runner as `corvid serve` answers it.
    if !ROUTES.is_empty() {{
        if let Some((entry, undo)) = activity_feed_route(&path) {{
            // Reading the feed is a GET; undoing an entry's change a POST.
            let allowed = if undo {{ Method::POST }} else {{ Method::GET }};
            if method != allowed {{
                return method_not_allowed(state, &method_text, &path, &[allowed.as_str()], request_id, started);
            }}
            let payload = {{
                let header = |name: &str| request.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
                let feed = serde_json::json!({{
                    "id": entry,
                    "undo": undo,
                    "query_string": query,
                    "cookie": header("cookie"),
                    "csrf_header": header("x-csrf-token"),
                }});
                format!("{{feed}}\n").into_bytes()
            }};
            return runner_answer(state, method_text, path, request_id, started, Run::Feed(payload), true).await;
        }}
    }}
    let matched = if ROUTES.is_empty() {{
        if method != Method::GET && method != Method::HEAD {{
            return method_not_allowed(state, &method_text, &path, &["GET"], request_id, started);
        }}
        None
    }} else {{
        let candidates = {live_candidates};
        if candidates.is_empty() {{
            return error_response(state, 404, &method_text, &path, "not_found", "no route answers this path", request_id, started);
        }}
        let declared: Vec<&str> = candidates.iter().map(|(index, _)| ROUTES[*index].0).collect();
        // A `GET` route answers `HEAD` too, as `corvid serve`'s does: the
        // handler runs and the answer goes back without its body.
        let answers = |declared: &str| declared == method.as_str() || (method == Method::HEAD && declared == "GET");
        match candidates.into_iter().find(|(index, _)| answers(ROUTES[*index].0)) {{
            Some(matched) => Some(matched),
            None => return method_not_allowed(state, &method_text, &path, &declared, request_id, started),
        }}
    }};
    let page = matched.as_ref().is_some_and(|(index, _)| ROUTES[*index].2);
    // The action the request calls, when its entry is one.
    let action = matched.as_ref().filter(|(index, _)| ROUTES[*index].3 == "action").and_then(|(index, _)| ROUTES[*index].1.strip_prefix("/actions/")).map(str::to_string);
    let body_kind = matched.as_ref().map_or("", |(index, _)| ROUTES[*index].3);
    // The route that reads a form, marked on its answer for a browser.
    let form_route = matched.as_ref().filter(|_| body_kind == "form").map(|(index, _)| *index);
    let request_headers = request.headers().clone();
    // A page's call over the live socket, which its record names.
    let live_call = request.extensions().get::<LiveCall>().is_some();
    // An action's call this server makes for an assistant, which its record
    // and trace name.
    let assistant_call = request.extensions().get::<AssistantCall>().cloned();
    // A `verified` route's delivery is read whole, declared body or not:
    // its signature covers the bytes that arrived.
    let webhook_headers: &[&str] = matched.as_ref().map_or(&[], |(index, _)| WEBHOOK_HEADERS[*index]);
    // A page route's runner is told what says whether a page script
    // fetched the page, and decides by the one rule `corvid serve` follows.
    let page_fetch = if page {{
        let mut given = serde_json::Map::new();
        for name in PAGE_FETCH_HEADERS {{
            if let Some(value) = request_headers.get(name).and_then(|value| value.to_str().ok()) {{
                given.insert(name.to_string(), serde_json::Value::String(value.to_string()));
            }}
        }}
        serde_json::Value::Object(given).to_string()
    }} else {{
        String::new()
    }};
    let delivery_headers = if webhook_headers.is_empty() {{
        String::new()
    }} else {{
        // A header sent more than once keeps its first value, as `corvid
        // serve` reads it.
        let mut given = serde_json::Map::new();
        for name in webhook_headers {{
            if let Some(value) = request_headers.get(*name).and_then(|value| value.to_str().ok()) {{
                given.insert(name.to_string(), serde_json::Value::String(value.to_string()));
            }}
        }}
        serde_json::Value::Object(given).to_string()
    }};
    let body = if body_kind.is_empty() && webhook_headers.is_empty() {{
        None
    }} else if body_kind == "upload" {{
        // An upload is handed to the runner as it arrives, after a line
        // with the request's media type, which names the parts' boundary.
        // The runner's reader stops at the route's declared limit and
        // answers as `corvid serve` does; a request it stopped reading is
        // dropped here as the runner closes its input.
        let media_type = request_headers.get(axum::http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or("").to_string();
        let (sender, chunks) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
        let mut data = request.into_body().into_data_stream();
        tokio::spawn(async move {{
            use tokio_stream::StreamExt;
            while let Some(Ok(chunk)) = data.next().await {{
                if sender.send(chunk.to_vec()).await.is_err() {{
                    break;
                }}
            }}
        }});
        Some(Given::Streamed(format!("{{media_type}}\n").into_bytes(), chunks))
    }} else {{
        // A form goes to the runner after a line with the request's media
        // type, as an upload does: the runner refuses any other type with
        // `415` inside the request's run, which records why, as `corvid
        // serve` refuses it.
        let media_line = (body_kind == "form").then(|| {{
            let media_type = request_headers.get(axum::http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or("");
            format!("{{}}\n", media_type.replace(['\r', '\n'], " "))
        }});
        match read_body(request.into_body()).await {{
            Ok(bytes) => Some(Given::Whole(media_line.map(String::into_bytes).unwrap_or_default().into_iter().chain(bytes.iter().copied()).collect())),
            Err(_) => return error_response(state, 413, &method_text, &path, BODY_TOO_LARGE[0], BODY_TOO_LARGE[1], request_id, started),
        }}
    }};
    // A route that reads who is signed in has its credentials go to the
    // runner on the first line of its standard input, ahead of any body,
    // never in its environment.
    // An action's call carries what its headers say there too: how its
    // input is written, and what it asks for that the runner must answer.
    // Whether the call asks for a run receipt (`Prefer: respond-async`),
    // read as `corvid serve` reads it (`run_receipts::prefers_async`).
    let asks_receipt = request_headers.get_all("prefer").iter().filter_map(|value| value.to_str().ok()).any(|value| {{
        value.split(',').any(|preference| preference.split(';').next().is_some_and(|token| token.trim().eq_ignore_ascii_case("respond-async")))
    }});
    // Whether the call's runner is told its body's length, and so reads
    // past the body for its person's cancel (`runs::Canceller`).
    let mut framed = false;
    let body = match matched.as_ref().filter(|(index, _)| ROUTES[*index].5 || ROUTES[*index].3 == "action") {{
        Some(_) => {{
            let header = |name: &str| request_headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
            let respond_async = asks_receipt;
            // A call that asks for a receipt says how long its body is, when
            // it is sent whole, so the runner reads the body by its length
            // and goes on listening for the cancel.
            let body_length = match &body {{
                None => Some(0),
                Some(Given::Whole(rest)) => Some(rest.len()),
                Some(Given::Streamed(..)) => None,
            }};
            framed = respond_async && body_length.is_some();
            let credentials = serde_json::json!({{
                "cookie": header("cookie"),
                "csrf_header": header("x-csrf-token"),
                "content_type": header("content-type"),
                "bearer": grant_bearer(&request_headers),
                "respond_async": respond_async,
                "body_length": if framed {{ body_length }} else {{ None }},
                // Its bytes as text, so a key that is not visible ASCII is
                // refused by the one check, as `corvid serve` refuses it.
                "idempotency_key": request_headers.get("idempotency-key").map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned()),
                "live": live_call,
                "assistant": assistant_call.is_some(),
                "hold": assistant_call.as_ref().and_then(|call| call.hold.clone()),
                "confirmed": assistant_call.as_ref().and_then(|call| call.confirmed.clone()),
                "said": assistant_call.as_ref().and_then(|call| call.said.clone()),
            }});
            let credentials = format!("{{credentials}}\n").into_bytes();
            Some(match body {{
                None => Given::Whole(credentials),
                Some(given) => given.after(credentials),
            }})
        }}
        None => body,
    }};
    // A route that answers a stream passes the runner's events on as they
    // come; an action's call that asked for a run receipt is answered with
    // one, and its run ends with its stream (`runs`).
    let receipt_asked = |index: usize| ROUTES[index].3 == "action" && asks_receipt;
    if let Some((index, segments)) = matched.as_ref().filter(|(index, _)| ROUTES[*index].4 && !receipt_asked(*index)) {{
        return stream_answer(state, method_text, path, request_id, started, (*index, segments.clone(), query, body, delivery_headers, page_fetch)).await;
    }}
    // The handler runs as its own process; waiting for it holds a thread
    // set aside for blocking work, never one of the server's own.
    let route = matched.as_ref().map(|(index, segments)| (*index, segments.clone(), query.clone(), body, delivery_headers, page_fetch));
    // How long it may run: its route's declared limit.
    let limit = matched.as_ref().map_or(WIDEST_LIMIT, |(index, _)| ROUTE_LIMITS[*index]);
    let run = route.map(Run::Route).unwrap_or(Run::Entry);
    // A call to an action that asked for a run receipt is answered with one
    // when its runner admits the run; a call it refuses first is answered
    // as any other (`runs`).
    let receipt_route = matched.as_ref().map(|(index, _)| *index).filter(|index| receipt_asked(*index));
    let output = if let Some(index) = receipt_route {{
        let (admitted_tx, admitted_rx) = tokio::sync::oneshot::channel();
        let progress = runs::new_progress();
        let reported = progress.clone();
        let canceller = runs::Canceller::new(framed);
        let held = canceller.clone();
        // An action that answers a stream: its events are heard as they
        // come, for the run's result.
        let heard = ROUTES[index].4.then(runs::StreamHeard::new);
        let hears = heard.clone();
        let mut finished = tokio::task::spawn_blocking(move || run_handler_admitting(ROUTE_LIMITS[index], run, Some((admitted_tx, reported, held, hears)), None));
        let first = tokio::select! {{
            biased;
            admitted = admitted_rx => Ok(admitted.ok()),
            done = &mut finished => Err(done),
        }};
        let done = match first {{
            Ok(admitted) => match admitted.and_then(|(said, announced, kept)| Some((serde_json::from_str::<runs::Admitted>(&said).ok()?, announced, kept))) {{
                Some((admitted, announced, kept)) => {{
                    let receipt = runs::admitted(state, index, admitted, announced, (progress, canceller, heard), finished, (method_text, path, request_id, started));
                    // The first call with its key: its receipt is its answer,
                    // given again to each retry, as `corvid serve` keeps it.
                    return match kept {{
                        Some(call) => keep_answer(call, receipt).await,
                        None => receipt,
                    }};
                }}
                None => finished.await,
            }},
            Err(done) => done,
        }};
        match done {{
            Ok(output) => output,
            Err(err) => Err(HandlerError::Spawn(err.to_string())),
        }}
    }} else {{
        // A plain call belongs to its caller's connection: when the caller
        // leaves first, this request is dropped, and its runner is stopped
        // and its record ended as the caller's leaving, as `corvid serve`
        // drops the call's work (`CallerWatch`).
        let watch = CallerWatch::new();
        let left = (watch.left(), format!("{{method_text}} {{path}}"));
        let output = match tokio::task::spawn_blocking(move || run_handler_admitting(limit, run, None, Some(left))).await {{
            Ok(output) => output,
            Err(err) => Err(HandlerError::Spawn(err.to_string())),
        }};
        watch.answered();
        output
    }};
    // The run that served the request, when the program records its runs
    //, named in `Corvid-Run` as `corvid serve`
    // names it, whatever the answer.
    let run = match &output {{
        Ok(out) => out.run.clone(),
        Err(HandlerError::TimedOut {{ run, .. }}) | Err(HandlerError::CallerLeft(run)) => run.clone(),
        Err(HandlerError::Spawn(_)) => None,
    }};
    let returned_error = output.as_ref().ok().and_then(|out| out.returned_error);
    let returned_refusal = output.as_ref().is_ok_and(|out| out.returned_refusal);
    // A run the server stopped at its limit names its call too: its caller
    // is answered late, and that answer is kept for its retries.
    let keep = match &output {{
        Ok(out) => out.keep.clone(),
        Err(HandlerError::TimedOut {{ keep, .. }}) => keep.clone(),
        Err(_) => None,
    }};
    let mut response = match output {{
        Ok(out) if out.status_success && matched.is_some() => {{
            let content_type = if page {{ "text/html; charset=utf-8" }} else {{ "application/json" }};
            // An action or a `json` route that ran and returned an error is
            // answered with the status its declared error type gives, as
            // `corvid serve` answers it; the body is the value it returned.
            let mut response = complete(state, &method_text, &path, returned_error.unwrap_or(200), content_type, out.stdout, request_id, started);
            // The address answers a part to a script and a whole page to a
            // person, so a cache keeps the two apart, as `corvid serve` says.
            if page {{
                response.headers_mut().append(axum::http::header::VARY, HeaderValue::from_static(PAGE_VARY));
            }}
            response
        }}
        Ok(out) if out.status_success => {{
            let body = out.stdout.trim().to_string();
            let json = format!("{{{{\"result\":{{:?}}}}}}", body);
            complete(state, &method_text, &path, 200, "application/json", json, request_id, started)
        }}
        // Only a route runner answers a refused request with exit 3; the
        // entry agent's exit codes are its own, and a failure.
        // A stop on a limit the program declared, answered with its code.
        Ok(out) if matched.is_some() && out.code == Some(ANSWER_EXIT) => match serde_json::from_str::<SignInEnvelope>(out.stdout.trim()) {{
            // A page sent with a refusal or a move says the same `Vary`.
            Ok(envelope) if page && matches!(envelope.body, SignInEnvelopeBody::Html(_)) => {{
                let mut response = relay_answer(state, &method_text, &path, request_id, started, envelope);
                response.headers_mut().append(axum::http::header::VARY, HeaderValue::from_static(PAGE_VARY));
                response
            }}
            Ok(envelope) => relay_answer(state, &method_text, &path, request_id, started, envelope),
            Err(reason) => {{
                log_failure(&request_id, &method_text, &path, "handler_failed", &reason.to_string());
                error_response(state, 500, &method_text, &path, "handler_failed", HANDLER_FAILED_DETAIL, request_id, started)
            }}
        }},
        Ok(out) if matched.is_some() && refusal_status(out.code).is_some() => {{
            pass_on(&out.stderr);
            let status = refusal_status(out.code).unwrap_or(400);
            let mut response = complete(state, &method_text, &path, status, "application/json", out.stdout.trim().to_string(), request_id, started);
            if matches!(out.code, Some(UNAUTHENTICATED_EXIT) | Some(FORBIDDEN_EXIT)) {{
                response.extensions_mut().insert(CallerRefused);
            }}
            response
        }}
        Ok(out) => {{
            log_failure(&request_id, &method_text, &path, "handler_failed", &out.failure());
            error_response(
                state,
                500,
                &method_text,
                &path,
                "handler_failed",
                HANDLER_FAILED_DETAIL,
                request_id,
                started,
            )
        }}
        // Past its limit: answered in the one shape of a failure, with
        // the sentence its run was ended with.
        Err(HandlerError::TimedOut {{ .. }}) => {{
            let (code, detail) = limit.late();
            error_response(state, LATE_STATUS, &method_text, &path, code, &detail, request_id, started)
        }}
        // Nobody is waiting for this answer: the caller went away, and this
        // request was dropped before it got here.
        Err(HandlerError::CallerLeft(_)) => Response::default(),
        Err(HandlerError::Spawn(err)) => {{
            log_failure(&request_id, &method_text, &path, "handler_spawn_failed", &err);
            error_response(
                state,
                500,
                &method_text,
                &path,
                "handler_spawn_failed",
                HANDLER_NOT_STARTED_DETAIL,
                request_id,
                started,
            )
        }}
    }};
    // The first call with its key: its answer is kept for its retries,
    // before it is given, so a retry that follows finds it.
    if let Some(call) = keep {{
        response = keep_answer(call, response).await;
    }}
    if let Some(value) = run.and_then(|run| HeaderValue::from_str(&run).ok()) {{
        response.headers_mut().insert("corvid-run", value);
    }}
    if let Some(name) = action {{
        // A returned refusal is drawn as a refused input is, not as an
        // error the action returned.
        response.extensions_mut().insert(AnsweredAction {{ name, returned_error: returned_error.is_some() && !returned_refusal }});
    }}
    if let Some(index) = form_route {{
        response.extensions_mut().insert(AnsweredFormRoute(index));
    }}
    response
}}

/// Answer a route whose handler returns a stream:
/// the runner writes its Server-Sent Events, and they are passed on
/// as they are written. The handler's time bounds the wait for the first
/// event; after that the stream runs while the client reads, as under
/// `corvid serve`. A client that leaves stops the runner. A runner that
/// stops without ending its stream is ended with `failed`, as serve ends a
/// stream whose failure has no more specific code.
async fn stream_answer(state: AppState, method_text: String, path: String, request_id: String, started: Instant, route: MatchedRequest) -> Response {{
    let (index, segments, query, body, delivery_headers, page_fetch) = route;
    let mut command = match handler_command() {{
        Ok(command) => command,
        Err(err) => {{
            log_failure(&request_id, &method_text, &path, "handler_spawn_failed", &err.to_string());
            return error_response(state, 500, &method_text, &path, "handler_spawn_failed", HANDLER_NOT_STARTED_DETAIL, request_id, started);
        }}
    }};
    if !delivery_headers.is_empty() {{
        command.env(ROUTE_HEADERS_ENV, delivery_headers);
    }}
    if !page_fetch.is_empty() {{
        command.env(PAGE_FETCH_HEADERS_ENV, page_fetch);
    }}
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if body.is_some() {{ Stdio::piped() }} else {{ Stdio::null() }})
        .env("CORVID_ROUTE", index.to_string())
        .env("CORVID_ROUTE_PATH", segments)
        .env("CORVID_ROUTE_QUERY", query)
        .env(FORMS_SCRIPT_TAG_ENV, FORMS_SCRIPT_TAG).env(EVENTS_SCRIPT_TAG_ENV, EVENTS_SCRIPT_TAG).env(QUANTITY_SCRIPT_TAG_ENV, QUANTITY_SCRIPT_TAG){live_report};
    let mut child = match command.spawn() {{
        Ok(child) => child,
        Err(err) => {{
            log_failure(&request_id, &method_text, &path, "handler_spawn_failed", &err.to_string());
            return error_response(state, 500, &method_text, &path, "handler_spawn_failed", HANDLER_NOT_STARTED_DETAIL, request_id, started);
        }}
    }};
    if let (Some(body), Some(stdin)) = (body, child.stdin.take()) {{
        body.feed(stdin);
    }}
    // The run the runner announces when it selects its route, and the rest
    // of its standard error, for the log.
    let (run_tx, run_rx) = std::sync::mpsc::channel::<Option<String>>();
    // The activity entry of the action call this stream answers, once
    // named, which this server ends if the run stops before its stream
    // opens.
    let activity = Arc::new(Mutex::new(None::<String>));
    let stderr_activity = activity.clone();
    let stderr = child.stderr.take();
    let stderr_reader = std::thread::spawn(move || {{
        let mut announced = false;
        let mut log = String::new();
        if let Some(stderr) = stderr {{
            for line in std::io::BufRead::lines(std::io::BufReader::new(stderr)).map_while(Result::ok) {{
                {live_heard}if let Some(id) = line.strip_prefix(ACTIVITY_LINE) {{
                    *stderr_activity.lock().unwrap() = Some(id.trim().to_string());
                    continue;
                }}
                match line.strip_prefix(RUN_LINE.trim_end()) {{
                    Some(id) if !announced => {{
                        announced = true;
                        let id = id.trim().to_string();
                        let _ = run_tx.send(Some(id).filter(|id| !id.is_empty()));
                    }}
                    _ => {{
                        log.push_str(&line);
                        log.push('\n');
                    }}
                }}
            }}
        }}
        if !announced {{
            let _ = run_tx.send(None);
        }}
        log
    }});
    let stdout = child.stdout.take();
    let runner = Arc::new(Mutex::new(child));
    let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (frames_tx, frames_rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(16);
    // How the stream opened: with its first event, or with a refusal the
    // runner printed before any (a bad parameter, no signed-in caller, too
    // little authority), answered by its exit status as any route's is.
    let (opened_tx, opened_rx) = tokio::sync::oneshot::channel::<Option<(Option<i32>, String)>>();
    let reader_runner = runner.clone();
    let reader_finished = finished.clone();
    let reader_activity = activity.clone();
    // Its declared limit covers reaching the first item, and then each
    // wait between items: a stream that stalls after it opened is stopped
    // too, never left open for ever. `moved` is when it last sent an item,
    // unset until it opens and while the caller is not ready for the next:
    // time the caller takes to read does not count.
    let limit = ROUTE_LIMITS[index];
    let moved = Arc::new(Mutex::new(None::<Instant>));
    let late = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Some(wait) = limit.wait() {{
        let (runner, finished, moved, late) = (runner.clone(), finished.clone(), moved.clone(), late.clone());
        std::thread::spawn(move || loop {{
            if finished.load(Ordering::Acquire) {{
                break;
            }}
            if moved.lock().unwrap().is_some_and(|moved| moved.elapsed() >= wait) {{
                late.store(true, Ordering::Release);
                say!("corvid server: a stream's runner did not stop itself at its request's limit, so the server stopped it");
                let _ = runner.lock().unwrap().kill();
                break;
            }}
            std::thread::sleep(Duration::from_millis(20));
        }});
    }}
    let (reader_moved, reader_late) = (moved.clone(), late.clone());
    let (log_id, log_method, log_path) = (request_id.clone(), method_text.clone(), path.clone());
    std::thread::spawn(move || {{
        let mut opened = Some(opened_tx);
        let mut last_event = String::new();
        let mut line = Vec::new();
        let mut chunk = [0u8; 8192];
        let mut stdout = stdout;
        let mut client_left = false;
        // The stream's items relayed to its caller.
        let mut relayed: u64 = 0;
        loop {{
            let read = match stdout.as_mut().map(|out| out.read(&mut chunk)) {{
                Some(Ok(read)) => read,
                _ => 0,
            }};
            if read == 0 {{
                break;
            }}
            if opened.is_some() && !chunk[..read].starts_with(b"event: ") {{
                // A refusal, not a stream: read it whole and answer it.
                let mut refusal = chunk[..read].to_vec();
                if let Some(out) = stdout.as_mut() {{
                    let _ = out.read_to_end(&mut refusal);
                }}
                let status = loop {{
                    match reader_runner.lock().unwrap().try_wait() {{
                        Ok(Some(status)) => break status.code(),
                        Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                        Err(_) => break None,
                    }}
                }};
                reader_finished.store(true, Ordering::Release);
                let _ = stderr_reader.join();
                if let Some(opened) = opened.take() {{
                    let _ = opened.send(Some((status, String::from_utf8_lossy(&refusal).trim().to_string())));
                }}
                return;
            }}
            let mut items = 0;
            for byte in &chunk[..read] {{
                if *byte == b'\n' {{
                    if let Some(name) = std::str::from_utf8(&line).ok().and_then(|text| text.strip_prefix("event: ")) {{
                        last_event = name.to_string();
                        if name == STREAM_CHUNK {{
                            items += 1;
                        }}
                    }}
                    line.clear();
                }} else {{
                    line.push(*byte);
                }}
            }}
            if let Some(opened) = opened.take() {{
                let _ = opened.send(None);
            }}
            // Waiting for the caller to take it is the caller's time.
            *reader_moved.lock().unwrap() = None;
            if frames_tx.blocking_send(Ok(chunk[..read].to_vec())).is_err() {{
                // The client left: stop the work nobody reads.
                client_left = true;
                let _ = reader_runner.lock().unwrap().kill();
                break;
            }}
            *reader_moved.lock().unwrap() = Some(Instant::now());
            relayed += items;
        }}
        // A caller who left while the runner was quiet: its stream was
        // dropped, which stopped the runner.
        let client_left = client_left || frames_tx.is_closed();
        // Waited for without holding the runner, so a client leaving can
        // still stop it.
        let status = loop {{
            match reader_runner.lock().unwrap().try_wait() {{
                Ok(Some(status)) => break Some(status),
                Ok(None) => {{}}
                Err(_) => break None,
            }}
            std::thread::sleep(Duration::from_millis(5));
        }};
        reader_finished.store(true, Ordering::Release);
        let log = stderr_reader.join().unwrap_or_default();
        let opened_stream = !last_event.is_empty();
        if client_left && last_event != STREAM_COMPLETED && last_event != STREAM_FAILED {{
            // The caller left before the stream ended: an action's call
            // says so, with the items it was sent, as `corvid serve` says it.
            if let Some(id) = reader_activity.lock().unwrap().take() {{
                end_stream_activity(&id, StreamEnd::CallerLeft, relayed);
            }}
            pass_on(&log);
        }} else if reader_late.load(Ordering::Acquire) && last_event != STREAM_COMPLETED && last_event != STREAM_FAILED {{
            // Stopped at its limit while waiting for its next item: its
            // caller is sent the limit's sentence as the stream's last
            // event, and an action's call is ended with it.
            let (code, detail) = limit.late();
            if let Some(id) = reader_activity.lock().unwrap().take() {{
                end_stream_activity(&id, StreamEnd::Late(&detail), relayed);
            }}
            log_failure(&log_id, &log_method, &log_path, code, &detail);
            pass_on(&log);
            let failed = format!("event: {{}}\ndata: {{}}\n\n", STREAM_FAILED, failure_body(code, &detail));
            let _ = frames_tx.blocking_send(Ok(failed.into_bytes()));
        }} else if last_event != STREAM_COMPLETED && last_event != STREAM_FAILED {{
            // An action's call whose run stopped is ended with the sentence
            // its caller is sent: as a stream's, once its stream opened, or
            // as any run's that did not answer.
            if let Some(id) = reader_activity.lock().unwrap().take() {{
                if opened_stream {{
                    end_stream_activity(&id, StreamEnd::Failed, relayed);
                }} else {{
                    end_activity(&id, HANDLER_FAILED_DETAIL);
                }}
            }}
            log_failure(&log_id, &log_method, &log_path, "handler_failed", &format!("the stream ended without completing ({{:?}}): {{}}", status.and_then(|status| status.code()), log.trim()));
            let failed = format!("event: {{}}\ndata: {{}}\n\n", STREAM_FAILED, failure_body("handler_failed", HANDLER_FAILED_DETAIL));
            let _ = frames_tx.blocking_send(Ok(failed.into_bytes()));
        }} else {{
            pass_on(&log);
        }}
        if let Some(opened) = opened.take() {{
            let _ = opened.send(None);
        }}
    }});
    let opened = match limit.wait() {{
        Some(wait) => tokio::time::timeout(wait, opened_rx).await,
        None => Ok(opened_rx.await),
    }};
    match opened {{
        Err(_) => {{
            let _ = runner.lock().unwrap().kill();
            let (code, detail) = limit.late();
            if let Some(id) = activity.lock().unwrap().take() {{
                end_activity(&id, &detail);
            }}
            return error_response(state, LATE_STATUS, &method_text, &path, code, &detail, request_id, started);
        }}
        Ok(Ok(Some((code, refusal)))) => {{
            let mut response = match refusal_status(code) {{
                Some(status) => complete(state, &method_text, &path, status, "application/json", refusal, request_id, started),
                // A refusal with a status of its own (an input sent as a
                // type the action does not read, a grant that does not
                // name it), relayed as any route's is.
                None if code == Some(ANSWER_EXIT) => match serde_json::from_str::<SignInEnvelope>(&refusal) {{
                    Ok(envelope) => relay_answer(state, &method_text, &path, request_id, started, envelope),
                    Err(reason) => {{
                        log_failure(&request_id, &method_text, &path, "handler_failed", &reason.to_string());
                        error_response(state, 500, &method_text, &path, "handler_failed", HANDLER_FAILED_DETAIL, request_id, started)
                    }}
                }},
                None => {{
                    if let Some(id) = activity.lock().unwrap().take() {{
                        end_activity(&id, HANDLER_FAILED_DETAIL);
                    }}
                    log_failure(&request_id, &method_text, &path, "handler_failed", &refusal);
                    error_response(state, 500, &method_text, &path, "handler_failed", HANDLER_FAILED_DETAIL, request_id, started)
                }}
            }};
            // A refusal after the runner announced its run names that run,
            // as any route's answer does, and as `corvid serve` names it.
            let run = tokio::task::spawn_blocking(move || run_rx.recv_timeout(Duration::from_secs(5)).ok().flatten()).await.ok().flatten();
            if let Some(value) = run.and_then(|run| HeaderValue::from_str(&run).ok()) {{
                response.headers_mut().insert("corvid-run", value);
            }}
            return response;
        }}
        Ok(_) => {{}}
    }}
    // The runner announced its run before its first event.
    let run = tokio::task::spawn_blocking(move || run_rx.recv_timeout(Duration::from_secs(5)).ok().flatten()).await.ok().flatten();
    REQUEST_TOTAL.fetch_add(1, Ordering::Relaxed);
    trace_response(&request_id, &method_text, &path, 200, started);
    maybe_shutdown(&state);
    let frames = RunnerFrames {{ frames: tokio_stream::wrappers::ReceiverStream::new(frames_rx), runner, finished }};
    let mut response = (StatusCode::OK, axum::body::Body::from_stream(frames)).into_response();
    let headers = response.headers_mut();
    headers.insert(axum::http::header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    headers.insert(axum::http::header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(answer_headers::REQUEST_ID, HeaderValue::from_str(&request_id).unwrap());
    if let Some(value) = run.and_then(|run| HeaderValue::from_str(&run).ok()) {{
        headers.insert("corvid-run", value);
    }}
    response
}}

/// A stream route's body: the runner's events as they come. Dropped before
/// the runner finished, which is a client that left, it stops the runner.
struct RunnerFrames {{
    frames: tokio_stream::wrappers::ReceiverStream<Result<Vec<u8>, std::io::Error>>,
    runner: Arc<Mutex<std::process::Child>>,
    finished: Arc<std::sync::atomic::AtomicBool>,
}}

impl tokio_stream::Stream for RunnerFrames {{
    type Item = Result<Vec<u8>, std::io::Error>;
    fn poll_next(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {{
        std::pin::Pin::new(&mut self.frames).poll_next(cx)
    }}
}}

impl Drop for RunnerFrames {{
    fn drop(&mut self) {{
        // The caller left: say so before the runner is stopped, so the
        // reader that sees the runner end also sees the caller gone and
        // records the call as left, not as a run that failed by itself.
        self.frames.close();
        if !self.finished.load(Ordering::Acquire) {{
            if let Ok(mut runner) = self.runner.lock() {{
                let _ = runner.kill();
            }}
        }}
    }}
}}

/// The status a route runner's refusal exit answers with: a bad request, no
/// signed-in caller, or a caller without the authority.
fn refusal_status(code: Option<i32>) -> Option<u16> {{
    match code? {{
        BAD_REQUEST_EXIT => Some(400),
        UNAUTHENTICATED_EXIT => Some(401),
        FORBIDDEN_EXIT => Some(403),
        _ => None,
    }}
}}

/// The public failure body, `{{"detail": sentence, "error": code}}`, in
/// the bytes `corvid serve` writes (`PublicFailure::body`, whose keys
/// serde_json writes in sorted order).
fn failure_body(error: &str, detail: &str) -> String {{
    format!("{{{{\"detail\":{{}},\"error\":{{}}}}}}", json_string(detail), json_string(error))
}}

/// The sign-in routes, from `corvid_runtime::sign_in::ROUTES`, the list
/// `corvid serve` mounts its login router from: each one's path, what it
/// is called to the runner, and the methods it answers. The development
/// sign-in page is answered by the runner, which serves it only for a
/// server started with `--dev-sign-in`.
const SIGN_IN_ROUTES: [(&str, &str, &[&str]); {sign_in_route_count}] = [{sign_in_routes}];

/// The sign-in route `path` reaches, by the rule every route is reached
/// by (`route_path`), with its provider and the methods it answers. A
/// trailing slash or an empty segment reaches none, as under `corvid serve`.
fn sign_in_route(path: &str) -> Option<(&'static str, String, Vec<Method>)> {{
    SIGN_IN_ROUTES.iter().find_map(|(pattern, route, methods)| {{
        let named = route_path::reaches(pattern, path)?;
        let provider = named.into_iter().find(|(name, _)| name == "provider").map(|(_, value)| value).unwrap_or_default();
        let methods = methods.iter().filter_map(|method| Method::from_bytes(method.as_bytes()).ok()).collect();
        Some((*route, provider, methods))
    }})
}}

/// The answer the runner printed for a sign-in request: what serve answers
/// for it, relaying only its status, `Location`, each `Set-Cookie` and its
/// body, never a header the runner names freely.
#[derive(serde::Deserialize)]
struct SignInEnvelope {{
    status: u16,
    location: Option<String>,
    #[serde(default)]
    set_cookies: Vec<String>,
    /// Every header of an answer kept for a retried call, as it was given.
    #[serde(default)]
    headers: Vec<(String, String)>,
    body: SignInEnvelopeBody,
}}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum SignInEnvelopeBody {{
    Empty,
    Text(String),
    Json(serde_json::Value),
    Html(String),
    /// A media route's answer (`-> image png`): the bytes, in their
    /// canonical base64url text, sent raw under their media type.
    Media {{ media_type: String, bytes: String }},
    /// An answer kept for a retried call: its body, base64url, its type
    /// among its headers.
    Kept(String),
}}

/// The approvals request `path` names: what is asked, of which approval,
/// and the method it is asked with.
/// Reached by the rule every route is (`route_path`), at the paths
/// `corvid serve` declares them.
fn approvals_route(path: &str) -> Option<(&'static str, Option<String>, Method)> {{
    [
        ("/__approvals", "list", Method::GET),
        ("/__approvals/{{id}}", "read", Method::GET),
        ("/__approvals/{{id}}/approve", "approve", Method::POST),
        ("/__approvals/{{id}}/deny", "deny", Method::POST),
    ]
    .into_iter()
    .find_map(|(pattern, asked, method)| {{
        route_path::reaches(pattern, path).map(|named| (asked, named.into_iter().next().map(|(_, id)| id), method))
    }})
}}

/// A request's whole body, when it is no larger than this server reads.
/// Past that, what is still arriving is taken and dropped, up to a bound
/// (`drain`), so the `413` that answers it reaches the client.
async fn read_body(body: axum::body::Body) -> Result<axum::body::Bytes, ()> {{
    use tokio_stream::StreamExt;
    let mut stream = body.into_data_stream();
    let mut kept: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {{
        let chunk = chunk.map_err(|_| ())?;
        if kept.len() + chunk.len() > MAX_REQUEST_BYTES {{
            drain(stream, kept.len() + chunk.len()).await;
            return Err(());
        }}
        kept.extend_from_slice(&chunk);
    }}
    Ok(kept.into())
}}

/// Take and drop what is still arriving of a body this server refuses, up
/// to `REFUSED_BODY_DRAIN_BYTES` in all and for at most
/// `REFUSED_BODY_DRAIN_MILLIS`. Answering while it arrives would close the
/// connection under the client: its next write fails, and on Windows the
/// close is a reset that can lose the answer.
async fn drain(mut stream: axum::body::BodyDataStream, mut taken: usize) {{
    use tokio_stream::StreamExt;
    let reading = async {{
        while taken <= REFUSED_BODY_DRAIN_BYTES {{
            match stream.next().await {{
                Some(Ok(chunk)) => taken += chunk.len(),
                _ => break,
            }}
        }}
    }};
    let _ = tokio::time::timeout(Duration::from_millis(REFUSED_BODY_DRAIN_MILLIS), reading).await;
}}

/// The grant a request presents: one `Authorization: Bearer` header, as
/// `corvid serve` reads it.
fn grant_bearer(headers: &axum::http::HeaderMap) -> Option<String> {{
    let mut given = headers.get_all("authorization").iter();
    let (Some(value), None) = (given.next(), given.next()) else {{ return None }};
    value.to_str().ok()?.strip_prefix("Bearer ").map(|token| token.trim().to_string())
}}

/// The confirmation route `path` names: the confirmation, and whether it
/// confirms or declines.
fn confirmation_route(path: &str) -> Option<(String, bool)> {{
    [("/__confirmations/{{id}}/confirm", true), ("/__confirmations/{{id}}/decline", false)]
        .into_iter()
        .find_map(|(pattern, confirm)| route_path::reaches(pattern, path).and_then(|named| named.into_iter().next()).map(|(_, id)| (id, confirm)))
}}

/// The grant route `path` names: whether it names one grant, and which.
/// Reached by the rule every route is (`route_path`), at the paths
/// `corvid serve` declares them.
fn delegations_route(path: &str) -> Option<(bool, Option<String>)> {{
    [("/__delegations", false), ("/__delegations/{{id}}", true)]
        .into_iter()
        .find_map(|(pattern, one)| route_path::reaches(pattern, path).map(|named| (one, named.into_iter().next().map(|(_, id)| id))))
}}

/// The person's activity feed `path` names: the list, or one entry by id,
/// and whether it asks to undo that entry's change. Reached by the rule
/// every route is (`route_path`), at the paths `corvid serve` declares.
fn activity_feed_route(path: &str) -> Option<(Option<String>, bool)> {{
    [("/__activity", false), ("/__activity/{{id}}", false), ("/__activity/{{id}}/undo", true)]
        .into_iter()
        .find_map(|(pattern, undo)| route_path::reaches(pattern, path).map(|named| (named.into_iter().next().map(|(_, id)| id), undo)))
}}

/// Answer a request the runner answers outside any route, a sign-in or the
/// person's activity feed, from the envelope it prints. A feed's answer is
/// `private`: one person's, never kept by a cache.
async fn runner_answer(state: AppState, method_text: String, path: String, request_id: String, started: Instant, run: Run, private: bool) -> Response {{
    let output = runner_output(run).await;
    answer_output(state, method_text, path, request_id, started, output, private)
}}

/// What the runner said for `run`, waited for on a thread set aside for
/// blocking work.
async fn runner_output(run: Run) -> Result<HandlerOutput, HandlerError> {{
    match tokio::task::spawn_blocking(move || run_handler(WIDEST_LIMIT, run)).await {{
        Ok(output) => output,
        Err(err) => Err(HandlerError::Spawn(err.to_string())),
    }}
}}

/// An assistant's request, answered by the runner. When the runner asks for
/// an action to be run, this server runs the action's own route for the
/// caller, marked as the assistant's, exactly as it runs a page's call, and
/// hands the answer back to the runner, which turns it into the tool result
/// `corvid serve` gives. A refusal of the caller is answered as it is, as
/// under `corvid serve`.
///
/// Its future is boxed and its type written out, as the action's route it
/// runs is answered by `handle_app`, which answers this request too.
fn assistant_answer(state: AppState, method_text: String, path: String, request_id: String, started: Instant, payload: Vec<u8>, credentials: axum::http::HeaderMap) -> std::pin::Pin<Box<dyn std::future::Future<Output = Response> + Send>> {{
    Box::pin(async move {{
    let output = runner_output(Run::Assistant(payload)).await;
    let asked = match &output {{
        Ok(out) if out.code == Some(RUN_ACTION_EXIT) => serde_json::from_str::<serde_json::Value>(out.stdout.trim()).ok(),
        _ => None,
    }};
    let Some(asked) = asked else {{
        return answer_output(state, method_text, path, request_id, started, output, true);
    }};
    let action = asked["action"].as_str().unwrap_or_default().to_string();
    let body = serde_json::to_vec(&asked["arguments"]).unwrap_or_default();
    let Ok(mut call) = Request::post(format!("/actions/{{action}}")).body(axum::body::Body::from(body)) else {{
        log_failure(&request_id, &method_text, &path, "handler_failed", "the assistant's call could not be made");
        return error_response(state, 500, &method_text, &path, "handler_failed", HANDLER_FAILED_DETAIL, request_id, started);
    }};
    *call.headers_mut() = credentials;
    call.headers_mut().insert(axum::http::header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let hold = asked["hold"].as_str().map(str::to_string);
    let confirmed = Some(asked["confirmed"].clone()).filter(|confirmed| !confirmed.is_null());
    let said = asked["said"].as_str().map(str::to_string);
    call.extensions_mut().insert(AssistantCall {{ hold: hold.clone(), confirmed: confirmed.clone(), said }});
    let response = handle_app(State(state.clone()), Method::POST, call).await;
    let caller_refused = response.extensions().get::<CallerRefused>().is_some();
    let status = response.status().as_u16();
    // The run the action's call was, which the tool result names in
    // `Corvid-Run` as `corvid serve` names it.
    let action_run = response.headers().get("corvid-run").cloned();
    // A confirmed call is answered as the action's route answers it, but
    // for a refusal, whose reason its history entry records.
    if confirmed.is_some() && !caller_refused && status != 400 {{
        return response;
    }}
    if confirmed.is_none() && caller_refused {{
        return response;
    }}
    // Read as `corvid serve` reads it for the tool result: its first MiB.
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap_or_default();
    let answered = serde_json::json!({{
        "answered": {{
            "action": action,
            "rpc_id": asked["rpc_id"],
            "status": status,
            "body": String::from_utf8_lossy(&bytes),
            "held": hold.is_some(),
            "confirmed": confirmed,
            "caller_refused": caller_refused,
        }},
    }});
    let mut response = runner_answer(state, method_text, path, request_id, started, Run::Assistant(format!("{{answered}}\n").into_bytes()), true).await;
    if let Some(run) = action_run {{
        response.headers_mut().insert("corvid-run", run);
    }}
    response
    }})
}}

/// The runner's `output` as this server's response.
fn answer_output(state: AppState, method_text: String, path: String, request_id: String, started: Instant, output: Result<HandlerOutput, HandlerError>, private: bool) -> Response {{
    // A runner that recorded what the request did in a run of its own (a
    // decision on an assistant's call, a grant made or revoked) announced
    // it, and the answer names it in `Corvid-Run`, as `corvid serve` does.
    let run = output.as_ref().ok().and_then(|out| out.run.clone());
    let mut response = runner_response(state, method_text, path, request_id, started, output, private);
    if let Some(value) = run.and_then(|run| HeaderValue::from_str(&run).ok()) {{
        response.headers_mut().insert("corvid-run", value);
    }}
    response
}}

/// [`answer_output`] but for the run it names.
fn runner_response(state: AppState, method_text: String, path: String, request_id: String, started: Instant, output: Result<HandlerOutput, HandlerError>, private: bool) -> Response {{
    let envelope = match output {{
        Ok(out) if out.code == Some(ANSWER_EXIT) => serde_json::from_str::<SignInEnvelope>(out.stdout.trim()).map_err(|error| error.to_string()),
        Ok(out) if refusal_status(out.code).is_some() => {{
            pass_on(&out.stderr);
            let status = refusal_status(out.code).unwrap_or(400);
            return complete(state, &method_text, &path, status, "application/json", out.stdout.trim().to_string(), request_id, started);
        }}
        Ok(out) => Err(out.failure()),
        Err(HandlerError::TimedOut {{ .. }}) => {{
            let (code, detail) = WIDEST_LIMIT.late();
            return error_response(state, LATE_STATUS, &method_text, &path, code, &detail, request_id, started);
        }}
        Err(HandlerError::CallerLeft(_)) => Err("the caller left before the runner answered".to_string()),
        Err(HandlerError::Spawn(err)) => Err(err),
    }};
    match envelope {{
        Ok(envelope) => {{
            let mut response = relay_answer(state, &method_text, &path, request_id, started, envelope);
            if private {{
                response.headers_mut().insert(axum::http::header::CACHE_CONTROL, HeaderValue::from_static(FEED_CACHE_CONTROL));
            }}
            response
        }}
        Err(reason) => {{
            log_failure(&request_id, &method_text, &path, "handler_failed", &reason);
            error_response(state, 500, &method_text, &path, "handler_failed", HANDLER_FAILED_DETAIL, request_id, started)
        }}
    }}
}}

/// An answer envelope as this server's response: its status, `Location`,
/// each `Set-Cookie` and its body, and nothing else the runner names.
fn relay_answer(state: AppState, method_text: &str, path: &str, request_id: String, started: Instant, envelope: SignInEnvelope) -> Response {{
    REQUEST_TOTAL.fetch_add(1, Ordering::Relaxed);
    if envelope.status >= 400 {{
        ERROR_TOTAL.fetch_add(1, Ordering::Relaxed);
    }}
    trace_response(&request_id, method_text, path, envelope.status, started);
    maybe_shutdown(&state);
    let status = StatusCode::from_u16(envelope.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut response = match envelope.body {{
        SignInEnvelopeBody::Empty => status.into_response(),
        SignInEnvelopeBody::Text(text) => (status, text).into_response(),
        SignInEnvelopeBody::Json(value) => (status, axum::Json(value)).into_response(),
        SignInEnvelopeBody::Html(page) => (status, axum::response::Html(page)).into_response(),
        SignInEnvelopeBody::Media {{ media_type, bytes }} => {{
            use base64::Engine as _;
            match base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(bytes.as_bytes()) {{
                Ok(bytes) => (status, [(axum::http::header::CONTENT_TYPE, media_type)], bytes).into_response(),
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(serde_json::json!({{ "error": "media_response_format", "detail": "the route's answer could not be read" }}))).into_response(),
            }}
        }}
        SignInEnvelopeBody::Kept(bytes) => {{
            use base64::Engine as _;
            match base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(bytes.as_bytes()) {{
                Ok(bytes) => {{
                    let mut response = (status, bytes).into_response();
                    response.headers_mut().remove(axum::http::header::CONTENT_TYPE);
                    response
                }}
                Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(serde_json::json!({{ "error": "handler_failed", "detail": HANDLER_FAILED_DETAIL }}))).into_response(),
            }}
        }}
    }};
    let headers = response.headers_mut();
    for (name, value) in envelope.headers {{
        if let (Ok(name), Ok(value)) = (axum::http::HeaderName::try_from(name), HeaderValue::try_from(value)) {{
            headers.append(name, value);
        }}
    }}
    if let Some(location) = envelope.location.and_then(|location| HeaderValue::from_str(&location).ok()) {{
        headers.insert(axum::http::header::LOCATION, location);
    }}
    for cookie in envelope.set_cookies {{
        if let Ok(cookie) = HeaderValue::from_str(&cookie) {{
            headers.append(axum::http::header::SET_COOKIE, cookie);
        }}
    }}
    headers.insert(answer_headers::REQUEST_ID, HeaderValue::from_str(&request_id).unwrap());
    response
}}

/// What the runner said of how people are signed in here, to say once the
/// server listens.
static SIGN_IN_NOTES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

/// Whether this deployment can sign people in: the runner builds the
/// sign-in context as it will for each request, with each provider's
/// credentials from the environment, so a missing one stops the server
/// now, by name, rather than at the first sign-in.
fn sign_in_problems() -> Vec<String> {{
    if !SIGNS_IN {{
        return Vec::new();
    }}
    let out = match handler_command().and_then(|mut command| command.env("CORVID_SIGN_IN_CHECK", "1").stdin(Stdio::null()).output()) {{
        Ok(out) => out,
        Err(error) => return vec![format!("this server cannot sign people in: its handlers did not start: {{error}}")],
    }};
    if out.status.success() {{
        // What the runner says of how people are signed in here, such as a
        // session cookie left unmarked over plain HTTP, as `corvid serve`
        // says it.
        // It is said once the server listens, after the line that says
        // where, as `corvid serve` says it.
        let lines = String::from_utf8_lossy(&out.stdout).lines().filter(|line| !line.trim().is_empty()).map(|line| format!("corvid server: {{line}}")).collect();
        let _ = SIGN_IN_NOTES.set(lines);
        return Vec::new();
    }}
    let said = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = said.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    // Settings it lacks, one per line; any other reason, in its own words.
    if lines.iter().all(|line| line.starts_with('`')) {{
        lines.into_iter().map(str::to_string).collect()
    }} else {{
        let reason = said.trim().trim_start_matches("corvid: ");
        vec![format!("this server cannot sign people in: {{reason}}")]
    }}
}}

/// Whether every table the program declares is in its database as
/// declared. The runner asks, through the runtime `corvid serve` asks with
/// (`corvid_runtime::tables::TablePresence`), and names this server in its
/// refusal; a table that is missing or behind stops the server here,
/// before it listens, never at the first request that reads it. A database
/// that cannot be asked is a warning, as under `corvid serve`.
fn check_tables() -> std::io::Result<()> {{
    if !CHECKS_TABLES {{
        return Ok(());
    }}
    let name = std::env::current_exe()
        .ok()
        .and_then(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "this server".to_string());
    let out = handler_command().and_then(|mut command| command
        .env("CORVID_TABLES_CHECK", "1")
        .env("CORVID_SERVER_NAME", &name)
        .stdin(Stdio::null())
        .output())?;
    let said = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {{
        pass_on(&said);
        return Ok(());
    }}
    say!("{{}}", said.trim_end());
    std::process::exit(1);
}}

/// Whether this machine has what the program's Python calls need: Python,
/// the plugin, each module and each of the program's files, unchanged. The
/// runner runs the start check `corvid serve` runs and exits 1 with its
/// refusal, which stops the server here, before it listens, never at the
/// first request that calls Python. A runner does not check again for each
/// request.
fn check_python() -> std::io::Result<()> {{
    if !CHECKS_PYTHON {{
        return Ok(());
    }}
    let out = handler_command().and_then(|mut command| command.env(PYTHON_CHECK_ENV, "1").stdin(Stdio::null()).output())?;
    if out.status.success() {{
        pass_on(&String::from_utf8_lossy(&out.stderr));
        return Ok(());
    }}
    start_progress::done();
    say!("{{}}", String::from_utf8_lossy(&out.stderr).trim_end());
    std::process::exit(1);
}}

/// Whether this server's runners can hold a large upload on disk, in a
/// directory made private: one that cannot be refuses to start, naming
/// why, as `corvid serve` refuses, never a silent fallback to memory.
fn check_held_uploads() -> std::io::Result<()> {{
    if !HOLDS_UPLOADS {{
        return Ok(());
    }}
    let out = handler_command().and_then(|mut command| command.env(HELD_UPLOADS_CHECK_ENV, "1").stdin(Stdio::null()).output())?;
    if out.status.success() {{
        return Ok(());
    }}
    say!("{{}}", String::from_utf8_lossy(&out.stderr).trim_end());
    std::process::exit(1);
}}

/// Whether this server can keep an upload for approval in a private
/// folder beside its held requests. The runner opens it as `corvid serve`
/// will, and removes the files a stopped server kept and never came to
/// hold (`corvid_runtime::kept_uploads`); one that cannot be made private
/// refuses to start, naming why.
fn check_kept_uploads() -> std::io::Result<()> {{
    if !KEEPS_UPLOADS {{
        return Ok(());
    }}
    let out = handler_command().and_then(|mut command| command.env(KEPT_UPLOADS_CHECK_ENV, "1").stdin(Stdio::null()).output())?;
    if out.status.success() {{
        return Ok(());
    }}
    say!("{{}}", String::from_utf8_lossy(&out.stderr).trim_end());
    std::process::exit(1);
}}

/// Whether every `verified` route's signing secret is set and keys its
/// scheme. The runner loads each as `corvid serve` loads it at start
/// (`corvid_runtime::webhook_route`), so a missing one stops the server
/// here, naming it, never at the first delivery.
fn check_webhooks() -> std::io::Result<()> {{
    if !VERIFIES_WEBHOOKS {{
        return Ok(());
    }}
    let out = handler_command().and_then(|mut command| command.env(WEBHOOKS_CHECK_ENV, "1").stdin(Stdio::null()).output())?;
    if out.status.success() {{
        return Ok(());
    }}
    say!("{{}}", String::from_utf8_lossy(&out.stderr).trim_end());
    std::process::exit(1);
}}

/// A `405` for a path that answers other methods, with the `allow` header
/// `corvid serve` sends: each method the path declares, in the order the
/// program declares them, a `GET` followed by the `HEAD` it also answers.
fn method_not_allowed(state: AppState, method: &str, path: &str, declared: &[&str], request_id: String, started: Instant) -> Response {{
    let mut allowed: Vec<&str> = Vec::new();
    for method in declared {{
        let answered: &[&str] = if *method == "GET" {{ &["GET", "HEAD"] }} else {{ std::slice::from_ref(method) }};
        for method in answered {{
            if !allowed.contains(method) {{
                allowed.push(method);
            }}
        }}
    }}
    let mut response = error_response(state, 405, method, path, "method_not_allowed", "method not allowed", request_id, started);
    if let Ok(allow) = HeaderValue::from_str(&allowed.join(",")) {{
        response.headers_mut().insert(axum::http::header::ALLOW, allow);
    }}
    response
}}

fn error_response(
    state: AppState,
    status: u16,
    method: &str,
    route: &str,
    kind: &str,
    message: &str,
    request_id: String,
    started: Instant,
) -> Response {{
    // The public failure answer both Corvid servers give (`failure_body`).
    // The request id travels in the `x-corvid-request-id` header.
    complete(state, method, route, status, "application/json", failure_body(kind, message), request_id, started)
}}

fn complete(
    state: AppState,
    method: &str,
    route: &str,
    status: u16,
    content_type: &str,
    body: String,
    request_id: String,
    started: Instant,
) -> Response {{
    REQUEST_TOTAL.fetch_add(1, Ordering::Relaxed);
    if status >= 400 {{
        ERROR_TOTAL.fetch_add(1, Ordering::Relaxed);
    }}
    trace_response(&request_id, method, route, status, started);
    let last = maybe_shutdown(&state);
    let mut response = (StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), body).into_response();
    let headers = response.headers_mut();
    // An empty answer, as `corvid serve` gives `/healthz`, carries no type.
    if content_type.is_empty() {{
        headers.remove(axum::http::header::CONTENT_TYPE);
    }} else {{
        headers.insert(axum::http::header::CONTENT_TYPE, HeaderValue::from_str(content_type).unwrap());
    }}
    headers.insert(answer_headers::REQUEST_ID, HeaderValue::from_str(&request_id).unwrap());
    // The connection stays open, except after the last answer a server
    // that stops after a set number of requests gives.
    if last {{
        headers.insert(axum::http::header::CONNECTION, HeaderValue::from_static("close"));
    }}
    response
}}

/// Count an answer, and stop the server after its set number of requests;
/// whether this was the last.
fn maybe_shutdown(state: &AppState) -> bool {{
    let handled = state.handled_requests.fetch_add(1, Ordering::Relaxed) + 1;
    if matches!(state.max_requests, Some(limit) if handled >= limit) {{
        if let Some(sender) = state.shutdown.lock().unwrap().take() {{
            let _ = sender.send(());
        }}
        return true;
    }}
    false
}}

/// What a runner said that this server does not read itself, such as a
/// run it could not send to its collector, passed on to the server's log
/// as `corvid serve`'s runtime writes it there. A run that failed is logged
/// by [`log_failure`] instead, with its request.
fn pass_on(said: &str) {{
    let said = said.trim();
    if !said.is_empty() {{
        say!("{{said}}");
    }}
}}

/// The full text of a failure, for the operator: the public answer
/// carries only a fixed sentence.
fn log_failure(request_id: &str, method: &str, route: &str, kind: &str, full: &str) {{
    say!(
        "{{{{\"event\":\"corvid.server.failure\",\"request_id\":{{}},\"method\":{{}},\"route\":{{}},\"kind\":{{}},\"error\":{{}}}}}}",
        json_string(request_id),
        json_string(method),
        json_string(route),
        json_string(kind),
        json_string(full)
    );
}}

fn trace_response(request_id: &str, method: &str, route: &str, status: u16, started: Instant) {{
    say!(
        "{{{{\"event\":\"corvid.server.request\",\"request_id\":{{}},\"method\":{{}},\"route\":{{}},\"status\":{{}},\"duration_ms\":{{}},\"effects\":[]}}}}",
        json_string(request_id),
        json_string(method),
        json_string(route),
        status,
        started.elapsed().as_millis()
    );
}}

struct HandlerOutput {{
    status_success: bool,
    code: Option<i32>,
    /// What the operating system said when it stopped the runner, for a
    /// runner that did not end by itself (`corvid_runtime::process_end`).
    stopped: Option<String>,
    stdout: String,
    stderr: String,
    /// The id of the run the route runner recorded, from its first line on
    /// standard error.
    run: Option<String>,
    /// The status the runner said its answer has, when the answer is a
    /// declared error an action returned.
    returned_error: Option<u16>,
    /// Whether that declared error is a returned refusal, answered as a
    /// refused input ([`RETURNED_REFUSAL_MARK`]).
    returned_refusal: bool,
    /// The call whose answer this server keeps for its retries, as the
    /// runner named it, when it is the first call with its key.
    keep: Option<String>,
}}

impl HandlerOutput {{
    /// What a runner that failed has to say: what it wrote to standard
    /// error, or, when it wrote nothing, how it ended. A runner the
    /// operating system stops writes nothing, and a failure line with no
    /// words tells an operator nothing.
    fn failure(&self) -> String {{
        process_end::failure_line(&self.stderr, self.code, self.stopped.as_deref())
    }}
}}

/// The run id a route runner announced on `stderr`, and the rest of what it
/// wrote there. The runtime may write before it announces, so the line is
/// looked for, not assumed first.
fn announced_run(stderr: String) -> (Option<String>, String) {{
    let mut run = None;
    let mut rest = String::with_capacity(stderr.len());
    for line in stderr.split_inclusive('\n') {{
        match line.strip_prefix(RUN_LINE) {{
            Some(id) if run.is_none() => run = Some(id.trim().to_string()).filter(|id| !id.is_empty()),
            _ => rest.push_str(line),
        }}
    }}
    (run, rest)
}}

/// The routes `path` reaches, by position, with the path's segments by name
/// as a JSON object; empty when no route answers it. Every route declared
/// at the one path that reaches it first (`route_path::outranks`), so the
/// methods they declare answer it, as under `corvid serve`.
fn match_route(path: &str) -> Vec<(usize, String)> {{
    let mut found: Vec<(usize, Vec<(String, String)>)> = ROUTES
        .iter()
        .enumerate()
        .filter_map(|(index, route)| route_path::reaches(route.1, path).map(|named| (index, named)))
        .collect();
    let first = found
        .iter()
        .map(|(index, _)| ROUTES[*index].1)
        .reduce(|best, pattern| if route_path::outranks(pattern, best) {{ pattern }} else {{ best }});
    found.retain(|(index, _)| Some(ROUTES[*index].1) == first);
    found
        .into_iter()
        .map(|(index, named)| {{
            let segments: serde_json::Map<String, serde_json::Value> =
                named.into_iter().map(|(name, value)| (name, serde_json::Value::String(value))).collect();
            (index, serde_json::Value::Object(segments).to_string())
        }})
        .collect()
}}

/// Which route a path reaches: `corvid serve`'s own rule, written here from
/// `corvid_runtime::route_path` when the server is built. The whole module
/// is copied so the two servers share one text; a function only `corvid
/// serve` calls is unused here, and that is not the person's to fix.
#[allow(dead_code)]
mod route_path {{
{route_path_source}
}}

/// How a runner the operating system stopped ended, in words: the text
/// `corvid run` says it with, written here from
/// `corvid_runtime::process_end` when the server is built. The whole module
/// is copied; what only another platform calls is unused here.
#[allow(dead_code)]
mod process_end {{
{process_end_source}
}}

/// How a fixed file is answered: `corvid serve`'s own rule, written here
/// from `corvid_runtime::asset_cache` when the server is built.
mod asset_cache {{
{asset_cache_source}
}}

/// Whether a cache may keep an answer and whether it is compressed:
/// `corvid serve`'s own rule, written here from
/// `corvid_runtime::answer_headers` when the server is built.
mod answer_headers {{
{answer_headers_source}
}}

/// The session cookie a signed-in browser sends
/// (`corvid_runtime::route_policy::SESSION_COOKIE`).
const SESSION_COOKIE: &str = {session_cookie};

/// Marks an answer that is one of the server's fixed files, the same bytes
/// for everyone (`answer_headers::Made::AFixedFile`).
#[derive(Clone, Copy)]
struct FixedFile;

/// Marks an answer that is one person's (`answer_headers::is_private`),
/// which is never compressed.
#[derive(Clone, Copy)]
struct PrivateAnswer;

/// Decide the headers of every answer by `answer_headers`: an answer the
/// program made for a caller who carries a sign-in is kept by no cache and
/// never compressed; a fixed file keeps its own policy.
async fn decide_answer_headers(request: Request<axum::body::Body>, next: Next) -> Response {{
    let cookies: Vec<&str> = request.headers().get_all(axum::http::header::COOKIE).iter().filter_map(|value| value.to_str().ok()).collect();
    let signed_in = answer_headers::carries_sign_in(request.headers().contains_key(axum::http::header::AUTHORIZATION), &cookies, SESSION_COOKIE);
    let mut response = next.run(request).await;
    let made = if response.extensions().get::<FixedFile>().is_some() {{
        answer_headers::Made::AFixedFile {{ needs_sign_in: false }}
    }} else {{
        answer_headers::Made::ByTheProgram
    }};
    if answer_headers::is_private(made, signed_in) {{
        // A cache rule the program wrote itself stays as written.
        if !response.headers().contains_key(axum::http::header::CACHE_CONTROL) {{
            response.headers_mut().insert(axum::http::header::CACHE_CONTROL, HeaderValue::from_static(answer_headers::PRIVATE));
        }}
        response.extensions_mut().insert(PrivateAnswer);
    }}
    // Every answer names its request. One the program's handler gave
    // carries the id its log line has; a fixed file, the contract and the
    // API document are given one here.
    if !response.headers().contains_key(answer_headers::REQUEST_ID) {{
        if let Ok(id) = HeaderValue::from_str(&request_id()) {{
            response.headers_mut().insert(answer_headers::REQUEST_ID, id);
        }}
    }}
    response
}}

/// Whether the compression layer compresses an answer: by
/// `answer_headers::compresses`, from its privacy and its type.
fn compresses_answer(_: StatusCode, _: axum::http::Version, headers: &axum::http::HeaderMap, extensions: &axum::http::Extensions) -> bool {{
    let content_type = headers.get(axum::http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or("");
    answer_headers::compresses(extensions.get::<PrivateAnswer>().is_some(), content_type)
}}

/// A method a fixed path does not take: `405`, with the `allow` header and
/// the failure body every other `405` carries.
async fn fixed_path_refused(State(state): State<AppState>, method: Method, uri: axum::http::Uri) -> Response {{
    method_not_allowed(state, method.as_str(), uri.path(), &["GET"], request_id(), Instant::now())
}}

enum HandlerError {{
    Spawn(String),
    /// The handler ran past its time and was stopped: the run it announced,
    /// if any, and the call whose answer is kept for its retries, if it
    /// named one, so the late answer its caller gets is kept as a runner
    /// that stopped itself would have kept it.
    TimedOut {{ run: Option<String>, keep: Option<String> }},
    /// The caller went away while a call it made was running, and the
    /// runner was stopped; the run it announced, if any. Nobody is
    /// answered.
    CallerLeft(Option<String>),
}}

/// The route a request runs: its position, its path segments as a JSON
/// object, its raw query, and its body when the route declares one.
// A matched route's position, path segments, query, body, for a
// `verified` route the signature headers as a JSON object (else empty),
// and for a page route the headers that say whether a script fetched it,
// as a JSON object (else empty).
type MatchedRequest = (usize, String, String, Option<Given>, String, String);

/// What a runner is given on its standard input: the whole of it, or a
/// beginning and then an upload's chunks as they arrive.
enum Given {{
    Whole(Vec<u8>),
    Streamed(Vec<u8>, tokio::sync::mpsc::Receiver<Vec<u8>>),
}}

impl Given {{
    /// `first`, then what this gives.
    fn after(self, mut first: Vec<u8>) -> Given {{
        match self {{
            Given::Whole(rest) => {{
                first.extend(rest);
                Given::Whole(first)
            }}
            Given::Streamed(start, chunks) => {{
                first.extend(start);
                Given::Streamed(first, chunks)
            }}
        }}
    }}

    /// Write it to the runner's input on a thread of its own, so a body
    /// larger than a pipe holds never stops the server. A runner that
    /// stops reading ends the writing.
    fn feed(self, stdin: std::process::ChildStdin) {{
        self.feed_then(stdin, drop);
    }}

    /// [`Given::feed`], then hand the runner's input to `then`, which may
    /// keep it open; an input that failed is let go.
    fn feed_then(self, mut stdin: std::process::ChildStdin, then: impl FnOnce(std::process::ChildStdin) + Send + 'static) {{
        std::thread::spawn(move || {{
            use std::io::Write;
            match self {{
                Given::Whole(body) => {{
                    if stdin.write_all(&body).is_err() {{
                        return;
                    }}
                }}
                Given::Streamed(start, mut chunks) => {{
                    if stdin.write_all(&start).is_err() {{
                        return;
                    }}
                    while let Some(chunk) = chunks.blocking_recv() {{
                        if stdin.write_all(&chunk).is_err() {{
                            return;
                        }}
                    }}
                }}
            }}
            let _ = stdin.flush();
            then(stdin);
        }});
    }}
}}

/// What one run of the handler serves: the program's entry agent (a
/// program with no routes), a matched route or action, or a sign-in, an
/// activity feed request or the question of what a browser is answered,
/// handed over on standard input.
enum Run {{
    Entry,
    Route(MatchedRequest),
    SignIn(Vec<u8>),
    Feed(Vec<u8>),
    Approvals(Vec<u8>),
    Delegations(Vec<u8>),
    Assistant(Vec<u8>),
    Browser(Vec<u8>),
}}

/// Keep `response`, the answer to the first call with its key, for its
/// retries: the runner keeps it in the store `corvid serve` keeps, by the
/// call it named. An answer that could not be kept is still given, and
/// its key frees itself as an unfinished call's does.
async fn keep_answer(call: String, response: Response) -> Response {{
    use base64::Engine as _;
    let (parts, body) = response.into_parts();
    let bytes = match axum::body::to_bytes(body, usize::MAX).await {{
        Ok(bytes) => bytes,
        Err(error) => {{
            say!("corvid server: an answer could not be kept for retries: {{error}}");
            return Response::from_parts(parts, axum::body::Body::empty());
        }}
    }};
    let headers: Vec<(String, String)> = parts.headers.iter().filter_map(|(name, value)| value.to_str().ok().map(|value| (name.to_string(), value.to_string()))).collect();
    let call: serde_json::Value = serde_json::from_str(&call).unwrap_or(serde_json::Value::Null);
    let given = serde_json::json!({{
        "call": call,
        "status": parts.status.as_u16(),
        "headers": headers,
        "body": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&bytes),
    }})
    .to_string();
    let kept = tokio::task::spawn_blocking(move || hand_to_keep(&given)).await;
    match kept {{
        Ok(Ok(())) => {{}}
        Ok(Err(problem)) => say!("corvid server: an answer could not be kept for retries: {{problem}}"),
        Err(error) => say!("corvid server: an answer could not be kept for retries: {{error}}"),
    }}
    Response::from_parts(parts, axum::body::Body::from(bytes))
}}

/// Keep, for the first call with its key named `call`, the answer for a
/// call that stopped part way: this server stopped its runner because its
/// caller left. The runner keeps it in the store, as it keeps an answer
/// ([`keep_answer`]); `run` is the call's run, which the answer names.
fn keep_stopped(call: &str, run: Option<&str>) {{
    let call: serde_json::Value = serde_json::from_str(call).unwrap_or(serde_json::Value::Null);
    let given = serde_json::json!({{ "call": call, "stopped": true, "run": run }}).to_string();
    if let Err(problem) = hand_to_keep(&given) {{
        say!("corvid server: the answer for a call stopped part way could not be kept for retries: {{problem}}");
    }}
}}

/// Hand `given` to a short run of the runner that keeps it in the store
/// (`KEEP_ANSWER_ENV`): an answer, or a call stopped part way.
fn hand_to_keep(given: &str) -> Result<(), String> {{
    let mut child = handler_command().and_then(|mut command| command.env(KEEP_ANSWER_ENV, "1").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()).map_err(|error| error.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {{
        use std::io::Write;
        stdin.write_all(given.as_bytes()).map_err(|error| error.to_string())?;
    }}
    let out = child.wait_with_output().map_err(|error| error.to_string())?;
    if out.status.success() {{ Ok(()) }} else {{ Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }}
}}

/// End the activity entry `id` of an action call whose run this server
/// stopped, or that ended without answering, with the sentence its caller
/// was answered. The runner leaves an entry its run ended as it is.
fn end_activity(id: &str, detail: &str) {{
    let ended = handler_command().and_then(|mut command| command
        .env("CORVID_ACTIVITY_END", id)
        .env("CORVID_ACTIVITY_END_DETAIL", detail)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status());
    if !ended.is_ok_and(|status| status.success()) {{
        say!("corvid server: the activity entry {{id}} could not be ended");
    }}
}}

/// How a stream this server relayed ended without its runner saying so.
enum StreamEnd<'a> {{
    /// Its caller went away.
    CallerLeft,
    /// Its runner stopped without a last event; its caller was sent the
    /// general failure.
    Failed,
    /// It was stopped at its declared limit, waiting for its next item;
    /// its caller was sent this sentence.
    Late(&'a str),
}}

/// End the activity entry `id` of an action call whose stream had opened
/// and ended `end` after `items_sent` items were relayed. The runner leaves
/// an entry its run ended as it is.
fn end_stream_activity(id: &str, end: StreamEnd, items_sent: u64) {{
    let Ok(mut command) = handler_command() else {{
        say!("corvid server: the activity entry {{id}} could not be ended");
        return;
    }};
    let detail = match end {{
        StreamEnd::Late(sentence) => sentence,
        StreamEnd::CallerLeft | StreamEnd::Failed => HANDLER_FAILED_DETAIL,
    }};
    command
        .env("CORVID_ACTIVITY_END", id)
        .env("CORVID_ACTIVITY_END_DETAIL", detail)
        .env(ACTIVITY_END_ITEMS_ENV, items_sent.to_string());
    if let StreamEnd::CallerLeft = end {{
        command.env(ACTIVITY_END_CALLER_LEFT_ENV, "1");
    }}
    let ended = command.stdin(Stdio::null()).stdout(Stdio::null()).status();
    if !ended.is_ok_and(|status| status.success()) {{
        say!("corvid server: the activity entry {{id}} could not be ended");
    }}
}}

fn run_handler(limit: RequestLimit, run: Run) -> Result<HandlerOutput, HandlerError> {{
    run_handler_admitting(limit, run, None, None)
}}

/// Whether the caller of a plain call has gone away: set when the request
/// waiting for the call's answer is dropped before it was answered.
struct CallerWatch(Arc<std::sync::atomic::AtomicBool>, bool);

impl CallerWatch {{
    fn new() -> Self {{
        Self(Arc::new(std::sync::atomic::AtomicBool::new(false)), false)
    }}

    /// What the runner's wait reads.
    fn left(&self) -> Arc<std::sync::atomic::AtomicBool> {{
        self.0.clone()
    }}

    /// The call was answered: its caller did not leave first.
    fn answered(mut self) {{
        self.1 = true;
    }}
}}

impl Drop for CallerWatch {{
    fn drop(&mut self) {{
        if !self.1 {{
            self.0.store(true, Ordering::Release);
        }}
    }}
}}

/// End the activity entry `id` of a plain call whose caller left, as the
/// caller's leaving; whether it was still pending, and so ended here.
fn end_caller_left(id: &str) -> bool {{
    let ended = handler_command().and_then(|mut command| command
        .env("CORVID_ACTIVITY_END", id)
        .env(ACTIVITY_END_CALLER_LEFT_ENV, "1")
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output());
    match ended {{
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).lines().any(|line| line.trim() == ACTIVITY_ENDED_LINE),
        _ => {{
            say!("corvid server: the activity entry {{id}} could not be ended");
            false
        }}
    }}
}}

/// [`run_handler`], for a call that asked for a run receipt: when its
/// runner says it admitted the run, `admitted` is sent what it said and the
/// run it announced, and the run then goes on past the handler's time, as
/// a run with a receipt does under `corvid serve`.
fn run_handler_admitting(limit: RequestLimit, run: Run, admission: Option<(tokio::sync::oneshot::Sender<(String, Option<String>, Option<String>)>, runs::Progress, Arc<runs::Canceller>, Option<runs::Heard>)>, left: Option<(Arc<std::sync::atomic::AtomicBool>, String)>) -> Result<HandlerOutput, HandlerError> {{
    let (admitted, progress, canceller, heard) = match admission {{
        Some((admitted, progress, canceller, heard)) => (Some(admitted), Some(progress), Some(canceller), heard),
        None => (None, None, None, None),
    }};
    let timeout = limit.wait();
    if timeout.is_some_and(|timeout| timeout.is_zero()) {{
        return Err(HandlerError::TimedOut {{ run: None, keep: None }});
    }}
    let mut command = handler_command().map_err(|err| HandlerError::Spawn(err.to_string()))?;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut body = None;
    match run {{
        Run::Route((index, segments, query, given, delivery_headers, page_fetch)) => {{
            if !delivery_headers.is_empty() {{
                command.env(ROUTE_HEADERS_ENV, delivery_headers);
            }}
            if !page_fetch.is_empty() {{
                command.env(PAGE_FETCH_HEADERS_ENV, page_fetch);
            }}
            command.env("CORVID_ROUTE", index.to_string()).env("CORVID_ROUTE_PATH", segments).env("CORVID_ROUTE_QUERY", query).env(FORMS_SCRIPT_TAG_ENV, FORMS_SCRIPT_TAG).env(EVENTS_SCRIPT_TAG_ENV, EVENTS_SCRIPT_TAG).env(QUANTITY_SCRIPT_TAG_ENV, QUANTITY_SCRIPT_TAG){live_report};
            command.stdin(if given.is_some() {{ Stdio::piped() }} else {{ Stdio::null() }});
            body = given;
        }}
        Run::SignIn(request) => {{
            command.env("CORVID_SIGN_IN", "1").stdin(Stdio::piped());
            body = Some(Given::Whole(request));
        }}
        Run::Feed(request) => {{
            command.env("CORVID_ACTIVITY_FEED", "1").stdin(Stdio::piped());
            body = Some(Given::Whole(request));
        }}
        Run::Approvals(request) => {{
            command.env({approvals_env}, "1").stdin(Stdio::piped());
            body = Some(Given::Whole(request));
        }}
        Run::Delegations(request) => {{
            command.env({delegations_env}, "1").stdin(Stdio::piped());
            body = Some(Given::Whole(request));
        }}
        Run::Assistant(request) => {{
            command.env({assistant_env}, "1").stdin(Stdio::piped());
            body = Some(Given::Whole(request));
        }}
        Run::Browser(request) => {{
            // A refused form drawn again loads the forms script, by its tag.
            command.env("CORVID_BROWSER_ANSWER", "1").env(FORMS_SCRIPT_TAG_ENV, FORMS_SCRIPT_TAG).stdin(Stdio::piped());
            body = Some(Given::Whole(request));
        }}
        Run::Entry => {{
            command.stdin(Stdio::null());
        }}
    }}
    let mut child = command.spawn().map_err(|err| HandlerError::Spawn(err.to_string()))?;
    // The body is written as the handler reads it, on a thread of its own,
    // so a body larger than a pipe holds never stops the server. A runner
    // told its body's length keeps its input after it, for the person's
    // cancel.
    if let (Some(body), Some(stdin)) = (body, child.stdin.take()) {{
        match canceller.filter(|canceller| canceller.listens()) {{
            Some(canceller) => body.feed_then(stdin, move |stdin| canceller.hold(stdin)),
            None => body.feed(stdin),
        }}
    }}
    // Both pipes are read as the handler writes them, so an answer larger
    // than a pipe holds never stops the handler before it can finish.
    let stdout_seen = Arc::new(Mutex::new(Vec::<u8>::new()));
    let stderr_seen = Arc::new(Mutex::new(String::new()));
    let answered = Arc::new(Mutex::new(None::<usize>));
    // The activity entry of the action call this run serves, once named.
    let activity = Arc::new(Mutex::new(None::<String>));
    // The status the runner said its returned error is answered with; 0
    // while it has said none.
    let returned_error = Arc::new(std::sync::atomic::AtomicU16::new(0));
    let returned_refusal = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // The call whose answer is kept for its retries, once named.
    let keep = Arc::new(Mutex::new(None::<String>));
    // Whether the runner admitted a run that answers with a receipt.
    let admitted_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let admitted = Arc::new(Mutex::new(admitted));
    let stdout_reader = {{
        let seen = stdout_seen.clone();
        let mut pipe = child.stdout.take();
        std::thread::spawn(move || {{
            let mut chunk = [0u8; 8192];
            // A stream's events are heard as they come, never held whole:
            // a run keeps its items up to its limit. What the runner says
            // before any event, a refusal, is kept as any answer is.
            let mut hearing = false;
            while let Some(Ok(read)) = pipe.as_mut().map(|pipe| pipe.read(&mut chunk)) {{
                if read == 0 {{
                    break;
                }}
                match &heard {{
                    Some(heard) if hearing || (seen.lock().unwrap().is_empty() && chunk[..read].starts_with(b"event: ")) => {{
                        hearing = true;
                        heard.lock().unwrap().hear(&chunk[..read]);
                    }}
                    _ => seen.lock().unwrap().extend_from_slice(&chunk[..read]),
                }}
            }}
        }})
    }};
    let stderr_reader = {{
        let seen = stderr_seen.clone();
        let answered = answered.clone();
        let activity = activity.clone();
        let returned_error = returned_error.clone();
        let returned_refusal = returned_refusal.clone();
        let keep = keep.clone();
        let admitted_seen = admitted_seen.clone();
        let admitted = admitted.clone();
        let pipe = child.stderr.take();
        std::thread::spawn(move || {{
            let Some(pipe) = pipe else {{ return }};
            for line in std::io::BufRead::lines(std::io::BufReader::new(pipe)).map_while(Result::ok) {{
                {live_heard}if let Some(id) = line.strip_prefix(ACTIVITY_LINE) {{
                    *activity.lock().unwrap() = Some(id.trim().to_string());
                    continue;
                }}
                if let Some(snapshot) = line.strip_prefix(PROGRESS_LINE) {{
                    if let (Some(progress), Ok(snapshot)) = (&progress, serde_json::from_str(snapshot.trim())) {{
                        runs::progressed(progress, snapshot);
                    }}
                    continue;
                }}
                if let Some(said) = line.strip_prefix(ADMITTED_LINE) {{
                    if let Some(sender) = admitted.lock().unwrap().take() {{
                        admitted_seen.store(true, Ordering::Release);
                        let (run, _) = announced_run(seen.lock().unwrap().clone());
                        // The call whose answer is kept for its retries, named
                        // before the run was admitted: its receipt is kept.
                        let kept = keep.lock().unwrap().take();
                        let _ = sender.send((said.trim().to_string(), run, kept));
                    }}
                    continue;
                }}
                if let Some(said) = line.strip_prefix(RETURNED_ERROR_LINE) {{
                    let said = said.trim_end();
                    let (status, refusal) = match said.strip_suffix(RETURNED_REFUSAL_MARK) {{
                        Some(status) => (status, true),
                        None => (said, false),
                    }};
                    if let Ok(status) = status.trim().parse::<u16>() {{
                        returned_error.store(status, Ordering::Release);
                        returned_refusal.store(refusal, Ordering::Release);
                        continue;
                    }}
                }}
                if let Some(call) = line.strip_prefix(KEEP_LINE) {{
                    *keep.lock().unwrap() = Some(call.trim().to_string());
                    continue;
                }}
                match line.strip_prefix(ANSWER_LINE).and_then(|length| length.trim().parse::<usize>().ok()) {{
                    Some(length) => *answered.lock().unwrap() = Some(length),
                    None => {{
                        let mut seen = seen.lock().unwrap();
                        seen.push_str(&line);
                        seen.push('\n');
                    }}
                }}
            }}
        }})
    }};
    let started = Instant::now();
    loop {{
        match child.try_wait() {{
            Ok(Some(status)) => {{
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                let stdout = String::from_utf8_lossy(&stdout_seen.lock().unwrap()).into_owned();
                let (run, stderr) = announced_run(stderr_seen.lock().unwrap().clone());
                // A run that answered passes on what it said; a run that
                // did not is logged as a failure by the request it served.
                if status.success() || status.code() == Some(ANSWER_EXIT) {{
                    pass_on(&stderr);
                }}
                // A run that ended without answering leaves its call's
                // entry to this server to end.
                if !status.success() && status.code() != Some(ANSWER_EXIT) {{
                    if let Some(id) = activity.lock().unwrap().take() {{
                        end_activity(&id, HANDLER_FAILED_DETAIL);
                    }}
                }}
                return Ok(HandlerOutput {{
                    status_success: status.success(),
                    code: status.code(),
                    stopped: process_end::stopped(&status),
                    stdout,
                    stderr,
                    run,
                    returned_error: Some(returned_error.load(Ordering::Acquire)).filter(|status| *status != 0),
                    returned_refusal: returned_refusal.load(Ordering::Acquire),
                    keep: keep.lock().unwrap().take(),
                }});
            }}
            Ok(None) => {{
                // The answer is complete while the run still ends, sending
                // its trace: answer now.
                let complete = *answered.lock().unwrap();
                if let Some(length) = complete.filter(|length| stdout_seen.lock().unwrap().len() >= *length) {{
                    let stdout = String::from_utf8_lossy(&stdout_seen.lock().unwrap()[..length]).into_owned();
                    let (run, stderr) = announced_run(stderr_seen.lock().unwrap().clone());
                    pass_on(&stderr);
                    let logged = stderr_seen.lock().unwrap().len();
                    let ending = (child, stderr_reader, stderr_seen, logged);
                    if reserve_export() {{
                        std::thread::spawn(move || {{
                            finish_after_answer(ending);
                            EXPORTS_IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
                        }});
                    }} else {{
                        // At the bound, this answer waits for its run, so a
                        // slow collector slows answers instead of growing the
                        // server.
                        finish_after_answer(ending);
                    }}
                    return Ok(HandlerOutput {{ status_success: true, code: Some(0), stopped: None, stdout, stderr, run, returned_error: Some(returned_error.load(Ordering::Acquire)).filter(|status| *status != 0), returned_refusal: returned_refusal.load(Ordering::Acquire), keep: keep.lock().unwrap().take() }});
                }}
                // A plain call whose caller went away is stopped, as
                // `corvid serve` drops its work; a recorded call's record
                // then says the caller left.
                if left.as_ref().is_some_and(|(left, _)| left.load(Ordering::Acquire)) {{
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stderr_reader.join();
                    let (run, _) = announced_run(stderr_seen.lock().unwrap().clone());
                    // The first call with its key, stopped before it
                    // answered: a retry is told at once that it stopped part
                    // way, as `corvid serve` keeps it when it drops the call.
                    if let Some(call) = keep.lock().unwrap().take() {{
                        keep_stopped(&call, run.as_deref());
                    }}
                    if let Some(id) = activity.lock().unwrap().take() {{
                        if end_caller_left(&id) {{
                            let route = left.as_ref().map(|(_, route)| route.as_str()).unwrap_or_default();
                            say!("corvid server: {{route}}: stopped, because {{CALLER_LEFT_UNANSWERED}}");
                        }}
                    }}
                    return Err(HandlerError::CallerLeft(run));
                }}
                // Past its limit, before a run with a receipt was admitted
                // (the limit covers reaching the receipt, not the run that
                // goes on after it): stopped, and its call's record ended
                // with the sentence its caller is answered with.
                if timeout.is_some_and(|timeout| started.elapsed() >= timeout) && !admitted_seen.load(Ordering::Acquire) {{
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stderr_reader.join();
                    let (run, _) = announced_run(stderr_seen.lock().unwrap().clone());
                    if limit.runner_stops_itself() {{
                        say!("corvid server: a runner did not stop itself at its request's limit, so the server stopped it");
                    }}
                    if let Some(id) = activity.lock().unwrap().take() {{
                        end_activity(&id, &limit.late().1);
                    }}
                    return Err(HandlerError::TimedOut {{ run, keep: keep.lock().unwrap().take() }});
                }}
                std::thread::sleep(Duration::from_millis(5));
            }}
            Err(err) => return Err(HandlerError::Spawn(err.to_string())),
        }}
    }}
}}

/// How long a runner that has answered may take to end, sending its trace,
/// before it is stopped.
const EXPORT_GRACE: Duration = Duration::from_secs(60);

/// How many answered runners may be ending at once, in the background.
const EXPORTS_BOUND: usize = 256;

static EXPORTS_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static EXPORTS_WAITED: AtomicUsize = AtomicUsize::new(0);

/// Take a place for one runner to end in the background, or say the bound
/// is reached, in the server's log now and then.
fn reserve_export() -> bool {{
    if EXPORTS_IN_FLIGHT.fetch_add(1, Ordering::AcqRel) < EXPORTS_BOUND {{
        return true;
    }}
    EXPORTS_IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    let waited = EXPORTS_WAITED.fetch_add(1, Ordering::Relaxed) + 1;
    if waited == 1 || waited.is_power_of_two() {{
        say!("corvid server: {{EXPORTS_BOUND}} answered runs are still sending their traces; {{waited}} answer(s) waited for theirs");
    }}
    false
}}

/// Wait, within the grace, for a runner that answered to end, and log what
/// it wrote after its answer, such as an export that failed.
fn finish_after_answer((mut child, stderr_reader, stderr_seen, logged): (std::process::Child, std::thread::JoinHandle<()>, Arc<Mutex<String>>, usize)) {{
    let started = Instant::now();
    loop {{
        match child.try_wait() {{
            Ok(Some(_)) | Err(_) => break,
            Ok(None) if started.elapsed() >= EXPORT_GRACE => {{
                say!("corvid server: a run that answered was still sending its trace after {{}} s, and was stopped", EXPORT_GRACE.as_secs());
                let _ = child.kill();
                let _ = child.wait();
                break;
            }}
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }}
    }}
    let _ = stderr_reader.join();
    let after = stderr_seen.lock().unwrap();
    pass_on(after.get(logged..).unwrap_or(""));
}}

/// How long one request may run, as the program declares it
/// (`corvid_ast::RequestLimit`), with the sentence a request past a
/// declared limit is answered with. A program gives the ones it declares,
/// so the others are never made, which is no mistake of its author's.
#[derive(Clone, Copy)]
#[allow(dead_code)]
enum RequestLimit {{
    /// The server declares none: the operator's `CORVID_HANDLER_TIMEOUT_MS`,
    /// as before the limit was declared, for the warning's period.
    Undeclared,
    /// `timeout: none`.
    NoLimit,
    /// `timeout: 30s`, and its sentence.
    Seconds(u64, &'static str),
}}

impl RequestLimit {{
    /// How long a request under this limit may run; `None` for no limit.
    fn wait(self) -> Option<Duration> {{
        match self {{
            Self::Undeclared => Some(handler_timeout()),
            Self::NoLimit => None,
            // The runner stops itself at a declared limit, ending its
            // run's trace and its call's record; this server stops a
            // runner that outlives it by a moment, as the last guard.
            Self::Seconds(seconds, _) => Some(Duration::from_secs(seconds) + RUNNER_STOP_GRACE),
        }}
    }}

    /// Whether a runner under this limit stops itself at it.
    fn runner_stops_itself(self) -> bool {{
        matches!(self, Self::Seconds(..))
    }}

    /// The code and sentence a request past this limit is answered with,
    /// and its run is ended with.
    fn late(self) -> (&'static str, String) {{
        match self {{
            Self::Seconds(_, sentence) => (LATE_CODE, sentence.to_string()),
            Self::Undeclared | Self::NoLimit => ("handler_timeout", format!("{{}}{{}}{{}}", HANDLER_TIMEOUT_DETAIL[0], handler_timeout().as_millis(), HANDLER_TIMEOUT_DETAIL[1])),
        }}
    }}
}}

/// How long past a declared limit this server waits for a runner to stop
/// itself before it stops the runner
/// (`corvid_runtime::request_limit::RUNNER_STOP_GRACE`).
const RUNNER_STOP_GRACE: Duration = Duration::from_millis({runner_stop_grace_ms});

fn handler_timeout() -> Duration {{
    let millis = std::env::var("CORVID_HANDLER_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(30_000);
    Duration::from_millis(millis)
}}

fn max_requests() -> Option<u64> {{
    std::env::var("CORVID_MAX_REQUESTS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|limit| *limit > 0)
}}

fn csrf_secret() -> Vec<u8> {{
    std::env::var("CORVID_CSRF_SECRET")
        .ok()
        .map(|value| value.into_bytes())
        .unwrap_or_default()
}}

fn build_id() -> String {{
    std::env::var("CORVID_BUILD_ID").unwrap_or_else(|_| "unknown".to_string())
}}

fn load_ops_signing() -> Result<Option<Arc<OpsSigning>>, String> {{
    let Some(raw) = std::env::var("CORVID_OPS_SIGNING_KEY").ok() else {{
        return Ok(None);
    }};
    let trimmed: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let seed = if trimmed.len() == 64 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {{
        let mut bytes = [0u8; 32];
        for (i, chunk) in trimmed.as_bytes().chunks_exact(2).enumerate() {{
            let hi = hex_nibble(chunk[0])
                .ok_or_else(|| "CORVID_OPS_SIGNING_KEY has non-hex characters".to_string())?;
            let lo = hex_nibble(chunk[1])
                .ok_or_else(|| "CORVID_OPS_SIGNING_KEY has non-hex characters".to_string())?;
            bytes[i] = (hi << 4) | lo;
        }}
        bytes
    }} else if raw.as_bytes().len() == 32 {{
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(raw.as_bytes());
        bytes
    }} else {{
        return Err(format!(
            "CORVID_OPS_SIGNING_KEY must be 64 hex chars or 32 raw bytes (got {{}} chars)",
            raw.len()
        ));
    }};
    let key = SigningKey::from_bytes(&seed);
    let key_id = std::env::var("CORVID_OPS_KEY_ID")
        .unwrap_or_else(|_| "deploy-key".to_string());
    Ok(Some(Arc::new(OpsSigning {{
        key: Arc::new(key),
        key_id: Arc::new(key_id),
    }})))
}}

fn hex_nibble(byte: u8) -> Option<u8> {{
    match byte {{
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }}
}}

fn verify_csrf(
    method: &str,
    headers: &axum::http::HeaderMap,
    secret: &[u8],
) -> Result<(), &'static str> {{
    // Safe methods pass through — GET / HEAD / OPTIONS are not
    // state-changing. Anything else (POST / PUT / PATCH /
    // DELETE / unknown) is treated as state-changing and the
    // double-submit verifier runs. Mirrors
    // `corvid-runtime::auth::csrf::CsrfRequestMethod::classify`.
    if matches!(method, "GET" | "HEAD" | "OPTIONS") {{
        return Ok(());
    }}
    let header_token = headers
        .get(CSRF_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("csrf header missing")?;
    let cookie_token = read_cookie(headers, CSRF_COOKIE).ok_or("csrf cookie missing")?;
    if header_token.as_bytes().ct_eq(cookie_token.as_bytes()).unwrap_u8() == 0 {{
        return Err("csrf header and cookie do not match");
    }}
    let (binding, supplied_hex) = header_token
        .split_once('.')
        .ok_or("csrf token malformed")?;
    if binding.is_empty() || supplied_hex.is_empty() {{
        return Err("csrf token malformed");
    }}
    let supplied = decode_hex(supplied_hex).ok_or("csrf token malformed")?;
    let expected = compute_csrf_hmac(binding, secret).ok_or("csrf secret invalid")?;
    if supplied.ct_eq(&expected).unwrap_u8() == 0 {{
        return Err("csrf token failed hmac verification");
    }}
    Ok(())
}}

fn compute_csrf_hmac(binding: &str, secret: &[u8]) -> Option<Vec<u8>> {{
    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    mac.update(CSRF_BINDING_DOMAIN);
    mac.update(binding.as_bytes());
    Some(mac.finalize().into_bytes().to_vec())
}}

fn read_cookie(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {{
    let raw = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    for entry in raw.split(';') {{
        let entry = entry.trim();
        if let Some((key, value)) = entry.split_once('=') {{
            if key.trim() == name {{
                let value = value.trim();
                if !value.is_empty() {{
                    return Some(value.to_string());
                }}
            }}
        }}
    }}
    None
}}

fn decode_hex(input: &str) -> Option<Vec<u8>> {{
    if !input.len().is_multiple_of(2) {{
        return None;
    }}
    let mut out = Vec::with_capacity(input.len() / 2);
    for pair in input.as_bytes().chunks_exact(2) {{
        let hi = decode_nibble(pair[0])?;
        let lo = decode_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }}
    Some(out)
}}

fn decode_nibble(byte: u8) -> Option<u8> {{
    match byte {{
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }}
}}

/// Every setting this server needs at start and lacks, or holds in a
/// form it cannot read, one line each. A value is never shown: it may be
/// a secret. The sign-in settings are asked of the runner, which knows
/// the program's providers; a setting named twice is named once.
fn runtime_config_problems() -> Vec<String> {{
    let mut problems: Vec<(String, String)> = Vec::new();
    let unset = |name: &str| std::env::var(name).map_or(true, |value| value.trim().is_empty());
    // A route that reads who is signed in reads the program's
    // session store, whose place its operator chooses; its CSRF secret is
    // `CORVID_CSRF_SECRET`, or the one kept in that store's directory.
    if ROUTES.iter().any(|route| route.5) && unset(DATA_DIR_ENV) {{
        problems.push((DATA_DIR_ENV.to_string(), format!("`{{DATA_DIR_ENV}}` is not set: {{STATE_NOT_DECLARED}}")));
    }}
    let not_valid = |name: &str, expected: &str| (name.to_string(), format!("`{{name}}` is not valid: expected {{expected}} (its value is not shown)"));
    if let Ok(port) = std::env::var("CORVID_PORT") {{
        if port.parse::<u16>().is_err() {{
            problems.push(not_valid("CORVID_PORT", "a port, 0 to 65535"));
        }}
    }}
    if let Ok(timeout) = std::env::var("CORVID_HANDLER_TIMEOUT_MS") {{
        if timeout.parse::<u64>().is_err() {{
            problems.push(not_valid("CORVID_HANDLER_TIMEOUT_MS", "a whole number of milliseconds"));
        }}
    }}
    if let Ok(limit) = std::env::var("CORVID_MAX_REQUESTS") {{
        if !matches!(limit.parse::<u64>(), Ok(value) if value > 0) {{
            problems.push(not_valid("CORVID_MAX_REQUESTS", "a whole number above 0"));
        }}
    }}
    // A setting that promised a protection it never gave is refused by
    // name, in the words `corvid serve` refuses it with.
    for (name, line) in RETIRED_SETTINGS {{
        if !unset(name) {{
            problems.push((name.to_string(), line.to_string()));
        }}
    }}
    for line in sign_in_problems() {{
        // The runner names a setting as `` `NAME` is not set: ... ``.
        let name = line.strip_prefix('`').and_then(|rest| rest.split_once('`')).map(|(name, _)| name.to_string()).unwrap_or_default();
        if name.is_empty() || !problems.iter().any(|(named, _)| *named == name) {{
            problems.push((name, line));
        }}
    }}
    problems.into_iter().map(|(_, line)| line).collect()
}}

/// Refuse to start when the handlers are missing or are not the ones this
/// server was built with. Checked first, before anything starts a runner.
fn check_handlers() -> std::io::Result<()> {{
    // A missing file is not a setting: say where the handlers were looked
    // for, before anything tries to start them.
    if !handler_path().is_file() {{
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "this server cannot start: its handlers are not at `{{}}`, where `corvid build` put them beside this server; keep the folders `corvid build` made together, or build again",
                handler_path().display()
            ),
        ));
    }}
    // Another build can replace the file, as a plain `corvid build` of a
    // program of the same name once did: say so, never run what is there.
    checked_runner("this server cannot start", "")
}}

/// Refuse to start, naming every problem at once, in plain words.
fn validate_runtime_config() -> std::io::Result<()> {{
    let problems = runtime_config_problems();
    if problems.is_empty() {{
        return Ok(());
    }}
    Err(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        format!("{{CANNOT_START}}\n  {{}}", problems.join("\n  ")),
    ))
}}

fn request_id() -> String {{
    let counter = REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("req-{{now}}-{{counter}}")
}}

fn json_string(value: &str) -> String {{
    format!("{{value:?}}")
}}
{live_module}{runs_module}{python_host_module}{server_start_module}{start_progress_module}"#
    )
}

