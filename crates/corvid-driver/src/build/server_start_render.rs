//! The start of a server `corvid build --target=server` makes
//! (`docs/proposals/a-request-that-never-answered-is-recorded.md`): the
//! generated module, filled with the names the runtime reads.

use corvid_runtime::unanswered_calls;

/// The generated module, appended to the server's source.
pub(super) fn render_module() -> String {
    let filled = [
        ("__HOLD_START_ENV__", format!("{:?}", unanswered_calls::HOLD_START_ENV)),
        ("__SERVER_START_ENV__", format!("{:?}", unanswered_calls::SERVER_START_ENV)),
        ("__STOP_LINE__", format!("{:?}", unanswered_calls::STOP_LINE)),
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
        assert!(!module.contains("__"), "a placeholder is left in the server start module");
        assert!(module.contains(&format!("const STOP_LINE: &str = {:?};", corvid_runtime::unanswered_calls::STOP_LINE)));
    }
}
