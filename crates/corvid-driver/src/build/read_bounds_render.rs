//! How long a built server lets a client take to send its request
//! (`docs/proposals/a-server-bounds-how-long-reading-a-request-takes.md`):
//! the generated module, filled with the bounds both Corvid servers keep
//! (`crate::request_limits`).

use crate::request_limits;

/// The generated module, appended to the server's source.
pub(super) fn render_module() -> String {
    let filled = [
        ("__HEAD_READ_SECS__", request_limits::HEAD_READ_SECS.to_string()),
        ("__KEPT_ALIVE_IDLE_SECS__", request_limits::KEPT_ALIVE_IDLE_SECS.to_string()),
        ("__BODY_WAIT_SECS__", request_limits::BODY_WAIT_SECS.to_string()),
        ("__BODY_FLOOR_BYTES_PER_SEC__", request_limits::BODY_FLOOR_BYTES_PER_SEC.to_string()),
        ("__BODY_TOO_SLOW_ERROR__", format!("{:?}", request_limits::BODY_TOO_SLOW_ERROR)),
        ("__BODY_TOO_SLOW_DETAIL__", format!("{:?}", request_limits::BODY_TOO_SLOW_DETAIL)),
        ("__TEST_READ_LIMIT_ENV__", format!("{:?}", request_limits::TEST_READ_LIMIT_ENV)),
    ];
    let mut module = include_str!("read_bounds_template.rs").to_string();
    for (name, value) in filled {
        module = module.replace(name, &value);
    }
    module
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_bound_is_filled_from_the_one_both_servers_keep() {
        let module = super::render_module();
        assert!(!module.contains("__"), "a name is left unfilled in the read-bounds module");
        assert!(module.contains(&format!("const KEPT_ALIVE_IDLE_SECS: u64 = {};", crate::request_limits::KEPT_ALIVE_IDLE_SECS)));
        assert!(module.contains(&format!("pub(crate) const BODY_TOO_SLOW_DETAIL: &str = {:?};", crate::request_limits::BODY_TOO_SLOW_DETAIL)));
    }
}
