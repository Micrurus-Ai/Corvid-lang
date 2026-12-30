//! How long a request may run, as its server, route or action declares it
//! (`docs/proposals/a-request-time-limit-is-declared.md`), and the one rule
//! both servers keep for it: which limit applies, when its clock runs, and
//! what a request past it is answered.
//!
//! `corvid serve` calls these directly. A built server is not linked
//! against this crate, so `corvid build` renders each route's limit
//! ([`RequestLimit`], whose rule is in `corvid_ast`) and its answer
//! ([`late_answer_body`]) into the server, and the server's clock follows
//! [`RequestClock`]'s rule.

use std::time::{Duration, Instant};

/// The status of a request past its limit. `504` is the status callers,
/// browsers and proxies already read as "this took too long".
pub const LATE_STATUS: u16 = 504;

pub use corvid_ast::RequestLimit;

/// How long a request may run under `limit`, when the source declares one.
pub fn duration(limit: RequestLimit) -> Option<Duration> {
    limit.seconds().map(Duration::from_secs)
}

/// The sentence a request past its limit is answered with, and its run's
/// record says: "this request did not finish within its 30-second limit".
pub fn late_sentence(seconds: u64) -> String {
    let unit = if seconds == 1 { "1-second".to_string() } else { format!("{seconds}-second") };
    format!("this request did not finish within its {unit} limit")
}

/// The public code of a request past its limit, in the one shape every
/// failure is answered in (`{"error": code, "detail": sentence}`). It is
/// its own code, apart from `handler_timeout`, which names a `try ...
/// timeout` that ran out and the limit an operator set before a server
/// declared one.
pub const LATE_CODE: &str = "request_timeout";

/// How long past a declared limit a runner is waited for to stop itself
/// before the process that started it stops it: the built server for a
/// route's runner, and an approval's runner for the run it resumes.
pub const RUNNER_STOP_GRACE: Duration = Duration::from_secs(1);

/// The JSON body of a request past its limit:
/// `{"error": "request_timeout", "detail": "<sentence>"}`.
pub fn late_answer_body(seconds: u64) -> String {
    serde_json::json!({ "error": LATE_CODE, "detail": late_sentence(seconds) }).to_string()
}

/// The clock of one request's limit. It starts once the request is read
/// and stops when its answer starts. A streamed answer is held to the limit
/// for reaching its first item, then again for each wait between items, so
/// a stream that stalls is ended too. Only running time counts: while the
/// request is held for a person, its clock stops, and it starts again from
/// zero when the request resumes.
#[derive(Debug, Clone, Copy)]
pub struct RequestClock {
    limit: Option<Duration>,
    since: Instant,
    held: bool,
}

impl RequestClock {
    /// A clock started `now`, when the request has been read.
    pub fn started(limit: RequestLimit, now: Instant) -> Self {
        Self { limit: duration(limit), since: now, held: false }
    }

    /// The moment the request is past its limit, if it has one and is
    /// running.
    pub fn deadline(&self) -> Option<Instant> {
        if self.held {
            return None;
        }
        self.limit.map(|limit| self.since + limit)
    }

    /// Whether the request is past its limit at `now`.
    pub fn is_late(&self, now: Instant) -> bool {
        self.deadline().is_some_and(|deadline| now >= deadline)
    }

    /// A streamed answer sent an item at `now`: the next wait starts.
    pub fn item_sent(&mut self, now: Instant) {
        self.since = now;
    }

    /// The request is held for a person's approval or confirmation: its
    /// clock stops.
    pub fn held(&mut self) {
        self.held = true;
    }

    /// The request resumed at `now`, after a person decided: its clock
    /// starts again from zero.
    pub fn resumed(&mut self, now: Instant) {
        self.held = false;
        self.since = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(seconds: Option<u64>) -> corvid_ast::RequestTimeout {
        corvid_ast::RequestTimeout { seconds, span: corvid_ast::Span::new(0, 0) }
    }

    /// A route's own line replaces its server's, `timeout: none` included;
    /// with neither, nothing is declared.
    #[test]
    fn a_routes_own_limit_replaces_its_servers() {
        let thirty = line(Some(30));
        let none = line(None);
        assert_eq!(RequestLimit::for_route(Some(&thirty), None), RequestLimit::Seconds(30));
        assert_eq!(RequestLimit::for_route(Some(&thirty), Some(&line(Some(5)))), RequestLimit::Seconds(5));
        assert_eq!(RequestLimit::for_route(Some(&thirty), Some(&none)), RequestLimit::NoLimit);
        assert_eq!(RequestLimit::for_route(None, Some(&thirty)), RequestLimit::Seconds(30));
        assert_eq!(RequestLimit::for_route(None, None), RequestLimit::Undeclared);
    }

    #[test]
    fn an_actions_own_limit_replaces_what_its_servers_agree_on() {
        let thirty = line(Some(30));
        let none = line(None);
        assert_eq!(RequestLimit::for_action([Some(&thirty), Some(&thirty)], None), Some(RequestLimit::Seconds(30)));
        assert_eq!(RequestLimit::for_action([Some(&thirty), Some(&none)], None), None);
        assert_eq!(RequestLimit::for_action([Some(&thirty), Some(&none)], Some(&line(Some(5)))), Some(RequestLimit::Seconds(5)));
        assert_eq!(RequestLimit::for_action([Some(&thirty)], Some(&none)), Some(RequestLimit::NoLimit));
        assert_eq!(RequestLimit::for_action([None], None), Some(RequestLimit::Undeclared));
        assert_eq!(RequestLimit::for_action(std::iter::empty(), None), Some(RequestLimit::Undeclared));
        assert_eq!(duration(RequestLimit::NoLimit), None);
        assert_eq!(duration(RequestLimit::Undeclared), None);
        assert_eq!(duration(RequestLimit::Seconds(2)), Some(Duration::from_secs(2)));
    }

    #[test]
    fn a_late_request_is_told_its_limit_in_words() {
        assert_eq!(late_sentence(30), "this request did not finish within its 30-second limit");
        assert_eq!(late_sentence(1), "this request did not finish within its 1-second limit");
        assert_eq!(late_answer_body(2), r#"{"detail":"this request did not finish within its 2-second limit","error":"request_timeout"}"#);
        assert_eq!(LATE_STATUS, 504);
    }

    /// A native runner stops a late request as a declared stop, and that
    /// stop says what both servers answer: the same status, code and words.
    #[test]
    fn a_late_stop_answers_as_a_late_request_does() {
        let stop = crate::public_failure_text::TypedStop::RequestLate { seconds: 2 };
        assert_eq!(stop.status(), LATE_STATUS);
        let body = serde_json::json!({ "error": stop.code(), "detail": stop.detail() }).to_string();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap(), serde_json::from_str::<serde_json::Value>(&late_answer_body(2)).unwrap());
    }

    #[test]
    fn the_clock_counts_running_time_and_each_wait_of_a_stream() {
        let start = Instant::now();
        let mut clock = RequestClock::started(RequestLimit::Seconds(2), start);
        assert_eq!(clock.deadline(), Some(start + Duration::from_secs(2)));
        assert!(!clock.is_late(start + Duration::from_millis(1999)));
        assert!(clock.is_late(start + Duration::from_secs(2)));

        // A stream's item starts the next wait.
        clock.item_sent(start + Duration::from_secs(1));
        assert!(!clock.is_late(start + Duration::from_millis(2999)));
        assert!(clock.is_late(start + Duration::from_secs(3)));

        // Held for a person, the clock stops; resumed, it starts from zero.
        clock.held();
        assert!(!clock.is_late(start + Duration::from_secs(3600)));
        clock.resumed(start + Duration::from_secs(3600));
        assert!(!clock.is_late(start + Duration::from_millis(3601_999)));
        assert!(clock.is_late(start + Duration::from_secs(3602)));

        let unlimited = RequestClock::started(RequestLimit::NoLimit, start);
        assert!(!unlimited.is_late(start + Duration::from_secs(86_400)));
    }
}
