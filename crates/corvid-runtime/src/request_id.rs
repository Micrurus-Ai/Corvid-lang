//! The id a server gives each request: it is sent on the answer in
//! `x-corvid-request-id` (`answer_headers::REQUEST_ID`) and written in the
//! server's log line for that request, so an operator can follow one
//! request from what a client saw to what the server logged.
//!
//! `corvid serve` makes its ids here. A built server is a separate program
//! that cannot depend on the runtime, and it makes its own in the server
//! `corvid build` writes (`request_id` in
//! `corvid-driver/src/build/server_render.rs`), in the same form. Until that
//! server is written from this file, as it is from `answer_headers`, the
//! test `the_two_servers_send_the_same_headers` holds both servers' ids to
//! [`well_formed`], so the two cannot drift apart unseen. This file uses
//! only the standard library so that it can be written into that server.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(1);

/// The id of the next request: `req-`, the moment in nanoseconds since
/// 1970, and a count of the requests this server has named, so two
/// requests in the same nanosecond still differ.
pub fn next() -> String {
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or(0);
    format!("req-{now}-{counter}")
}

/// Whether `id` has the form every Corvid server gives a request's id:
/// `req-<digits>-<digits>`.
pub fn well_formed(id: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let mut parts = id.strip_prefix("req-").unwrap_or("").splitn(2, '-');
    matches!((parts.next(), parts.next()), (Some(moment), Some(count)) if digits(moment) && digits(count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_request_gets_an_id_of_its_own_in_the_one_form() {
        let (first, second) = (next(), next());
        assert_ne!(first, second);
        assert!(well_formed(&first) && well_formed(&second), "{first} {second}");
    }

    #[test]
    fn an_id_in_another_form_is_not_well_formed() {
        for id in ["", "req-", "req-12", "req-12-", "req--3", "req-12-3x", "abc-12-3", "req-12-3-4"] {
            assert!(!well_formed(id), "{id}");
        }
        assert!(well_formed("req-1766880000000000000-42"));
    }
}
