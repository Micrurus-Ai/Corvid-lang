//! The start of a server `corvid build --target=server` makes
//! (`docs/proposals/a-built-server-holds-its-own-start.md`): the generated
//! module, filled with the names the runtime reads and the runtime's own
//! lock code.

use corvid_runtime::unanswered_calls;

/// The generated module, appended to the server's source.
pub(super) fn render_module() -> String {
    let filled = [
        ("__SERVER_START_ENV__", format!("{:?}", unanswered_calls::SERVER_START_ENV)),
        ("__END_ENDED_ENV__", format!("{:?}", unanswered_calls::END_ENDED_ENV)),
        ("__END_OWN_ENV__", format!("{:?}", unanswered_calls::END_OWN_ENV)),
        ("__STARTS_DIR__", format!("{:?}", unanswered_calls::STARTS_DIR)),
        ("__PROCESS_LOCK_SOURCE__", corvid_runtime::PROCESS_LOCK_SOURCE.to_string()),
        ("__LIVE_PROCESS_SOURCE__", corvid_runtime::LIVE_PROCESS_SOURCE.to_string()),
    ];
    let mut module = include_str!("server_start_template.rs").to_string();
    for (name, value) in filled {
        module = module.replace(name, &value);
    }
    module
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_name_is_filled_from_the_runtime() {
        let module = super::render_module();
        for name in ["__SERVER_START_ENV__", "__END_ENDED_ENV__", "__END_OWN_ENV__", "__STARTS_DIR__", "__PROCESS_LOCK_SOURCE__", "__LIVE_PROCESS_SOURCE__"] {
            assert!(!module.contains(name), "{name} is left in the server start module");
        }
        assert!(module.contains(&format!("const STARTS_DIR: &str = {:?};", corvid_runtime::unanswered_calls::STARTS_DIR)));
        assert!(module.contains(corvid_runtime::LIVE_PROCESS_SOURCE), "the runtime's own lock code, not a copy");
    }
}
