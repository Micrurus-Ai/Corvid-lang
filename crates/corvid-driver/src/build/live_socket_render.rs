//! The live socket of a server `corvid build --target=server` makes, for a
//! program with a `live` route (`docs/proposals/live-routes-in-a-built-server.md`):
//! the generated module, filled from the runtime's own constants, and the
//! pieces the rest of the generated server adds for it.

use corvid_codegen_cl::route_runner::RunnerRoute;
use std::borrow::Cow;

/// What a server with live routes carries: the runner entries that are
/// live declarations, and the live client's modules
/// (`crate::live_script`, the bytes `corvid serve` sends).
pub(super) struct LiveSocket {
    entries: Vec<usize>,
    /// The entries whose `requires` needs a signed-in caller.
    signed_in: Vec<usize>,
    assets: Vec<(&'static str, &'static str, Cow<'static, [u8]>)>,
}

impl LiveSocket {
    /// The live socket of a program with `routes` and the contract's live
    /// declarations, or `None` when it declares none.
    pub(super) fn of(routes: &[RunnerRoute], live: &[corvid_abi::app_contract::ContractLive]) -> anyhow::Result<Option<Self>> {
        let entries: Vec<usize> = routes.iter().enumerate().filter(|(_, route)| route.live.is_some()).map(|(index, _)| index).collect();
        if entries.is_empty() {
            return Ok(None);
        }
        let signed_in = entries.iter().copied().filter(|index| routes[*index].policy.as_ref().is_some_and(|policy| policy.requires_auth())).collect();
        Ok(Some(Self { entries, signed_in, assets: crate::live_script::for_contract(live)? }))
    }
}

/// The generated module, appended to the server's source.
pub(super) fn render_module(live: &LiveSocket) -> String {
    use corvid_runtime::{ffi_bridge, live_socket};
    let refusal = |(status, code, detail): (u16, &str, &str)| format!("({status}, {code:?}, {detail:?})");
    let list = |entries: &[usize]| entries.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
    let filled = [
        ("__PATH__", format!("{:?}", live_socket::PATH)),
        ("__PROTOCOL__", format!("{:?}", live_socket::PROTOCOL)),
        ("__ACTION_PROTOCOL__", format!("{:?}", live_socket::ACTION_PROTOCOL)),
        ("__IDLE_SECONDS__", live_socket::IDLE_SECONDS.to_string()),
        ("__BACKLOG__", live_socket::BACKLOG.to_string()),
        ("__MOST_MESSAGE_BYTES__", live_socket::MOST_MESSAGE_BYTES.to_string()),
        ("__CLOSE_SHUTDOWN__", live_socket::CLOSE_SHUTDOWN.to_string()),
        ("__CLOSE_PROTOCOL__", live_socket::CLOSE_PROTOCOL.to_string()),
        ("__CLOSE_SESSION_ENDED__", live_socket::CLOSE_SESSION_ENDED.to_string()),
        ("__CLOSE_UNAVAILABLE__", live_socket::CLOSE_UNAVAILABLE.to_string()),
        ("__LIVE_ENV__", format!("{:?}", ffi_bridge::LIVE_ENV)),
        ("__LISTEN_ENV__", format!("{:?}", ffi_bridge::LIVE_LISTEN_ENV)),
        ("__SESSION_LINE__", format!("{:?}", ffi_bridge::SESSION_LINE)),
        ("__COMMITTED_LINE__", format!("{:?}", ffi_bridge::COMMITTED_LINE)),
        ("__REPORT_COMMITS_ENV__", format!("{:?}", ffi_bridge::REPORT_COMMITS_ENV)),
        ("__UNKNOWN_ACTION__", refusal(live_socket::UNKNOWN_ACTION)),
        ("__TOO_MANY_CALLS__", refusal(live_socket::TOO_MANY_CALLS)),
        ("__STREAMING_ACTION__", refusal(live_socket::STREAMING_ACTION)),
        ("__INPUT_TOO_LARGE__", refusal(live_socket::INPUT_TOO_LARGE)),
        ("__CSRF_INVALID__", refusal(live_socket::CSRF_INVALID)),
        ("__MOST_CALLS_IN_FLIGHT__", live_socket::MOST_CALLS_IN_FLIGHT.to_string()),
        ("__MOST_INPUT_BYTES__", live_socket::MOST_INPUT_BYTES.to_string()),
        ("__FORM_ERROR_ENV__", format!("{:?}", ffi_bridge::FORM_ERROR_ENV)),
        ("__RUN_HEADER__", format!("{:?}", "corvid-run")),
        ("__ENTRIES__", list(&live.entries)),
        ("__SIGNED_IN__", list(&live.signed_in)),
    ];
    let mut module = include_str!("live_socket_template.rs").to_string();
    for (name, value) in filled {
        module = module.replace(name, &value);
    }
    module
}

/// The router's routes for the socket and the live client's modules.
pub(super) fn routes(live: &LiveSocket) -> String {
    let mut routes = String::from("\n        .route(live::PATH, get(live::upgrade))");
    for (name, mime, bytes) in &live.assets {
        let text = String::from_utf8_lossy(bytes);
        routes.push_str(&format!(
            "\n        .route({:?}, get(|| async {{ ([(axum::http::header::CONTENT_TYPE, {mime:?})], {text:?}).into_response() }}))",
            format!("/target/wasm/{name}")
        ));
    }
    routes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every place the template marks is filled.
    #[test]
    fn the_module_leaves_nothing_unfilled() {
        let live = LiveSocket { entries: vec![0, 2], signed_in: vec![2], assets: Vec::new() };
        let module = render_module(&live);
        let unfilled: Vec<&str> = module.split("__").skip(1).step_by(2).filter(|name| name.chars().all(|c| c.is_ascii_uppercase() || c == '_') && !name.is_empty()).collect();
        assert!(unfilled.is_empty(), "unfilled: {unfilled:?}");
        assert!(module.contains("pub const ENTRIES: &[usize] = &[0, 2];"));
        assert!(module.contains("const SIGNED_IN: &[usize] = &[2];"));
        assert!(module.contains(&format!("const CLOSE_SESSION_ENDED: u16 = {};", corvid_runtime::live_socket::CLOSE_SESSION_ENDED)));
    }
}
