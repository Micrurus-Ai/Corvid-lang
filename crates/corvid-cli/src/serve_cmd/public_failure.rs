//! `corvid serve`'s side of the public failure answers. The mapping from
//! a handler error to its code and fixed sentence lives in
//! [`corvid_driver::public_failure`], where the server `corvid build`
//! generates reads it too; this module logs the full error for the
//! operator.

pub(super) use corvid_driver::public_failure::{public_failure, rule_to_ask_first, unencodable_item, PublicFailure};

/// Write the full error to the server's standard error, tagged with the
/// route, so the operator sees what the public answer leaves out.
pub(super) fn log_failure(route: &str, failure: &PublicFailure, full: &str) {
    log_internal_failure(route, failure.error, full);
}

/// The one line the operator sees for a failure whose full text the
/// answer leaves out: what failed, its public code, and the cause. A log
/// is read and shared, so every secret the process knows and the password
/// of any address in the cause are replaced first, as a trace replaces
/// them.
pub(super) fn log_internal_failure(route: &str, code: &str, full: &str) {
    eprintln!("{}", failure_line(route, code, full));
}

fn failure_line(route: &str, code: &str, full: &str) -> String {
    format!("corvid serve: {route} failed ({code}): {}", corvid_runtime::redact::of_the_process().redact_within(full))
}

#[cfg(test)]
mod tests {
    use super::failure_line;

    /// The operator's line for a failed request holds no secret the
    /// program read and no password from an address in the cause.
    #[test]
    fn the_servers_failure_line_holds_no_secret() {
        corvid_runtime::known_secrets::note("fake-credential-in-a-server-log");
        let line = failure_line("POST /orders", "handler_failed", "refused fake-credential-in-a-server-log at postgres://app:fake-password-in-a-server-log@db.internal/orders");
        assert!(!line.contains("fake-credential-in-a-server-log"), "the server log printed a secret the program read");
        assert!(!line.contains("fake-password-in-a-server-log"), "the server log printed the password of an address");
        assert_eq!(line, "corvid serve: POST /orders failed (handler_failed): refused <redacted> at postgres://app:<redacted>@db.internal/orders");
    }
}
