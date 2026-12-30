//! The codes and sentences of the public failure answers a native route
//! runner writes itself. `corvid_driver::public_failure` maps a handler's
//! error to its answer for both servers and builds these answers from
//! here, so a route runner and `corvid serve` send the same words.

/// A failure the mapping has no more specific code for.
pub const HANDLER_FAILED: (&str, &str) = ("handler_failed", "the request handler failed; the server log has the details");

/// A request that reached an `ask` or a `choose`: its caller is at a page or
/// a client, not at the server, so nobody can answer it. The question's own
/// text can hold data, so the server log carries it, not this answer.
pub const NO_PERSON_TO_ASK: (&str, &str) = (
    "no_person_to_ask",
    "this request asked a person a question, and a served request has no one at the server to answer it; the action should take the answer as its input",
);

/// A stream item that did not encode as the route's declared item type.
pub const UNENCODABLE_ITEM: (&str, &str) = ("unencodable_item", "a stream item did not match the route's declared item type");

/// The timeout sentence around its number. The server `corvid build`
/// generates reads its timeout at run time, so it embeds the two parts and
/// joins them as [`timeout_detail`] does.
pub const TIMEOUT_DETAIL: [&str; 2] = ["the handler did not finish within its ", " ms timeout"];

/// The detail for a handler stopped by its `milliseconds` timeout.
pub fn timeout_detail(milliseconds: u128) -> String {
    format!("{}{milliseconds}{}", TIMEOUT_DETAIL[0], TIMEOUT_DETAIL[1])
}

/// A stop a program declared, which both servers answer with its own code
/// rather than [`HANDLER_FAILED`]: a limit the source states, reached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TypedStop {
    /// An `@budget` the spend passed.
    Budget { budget: f64 },
    /// A prompt's token limit, reached while it streamed.
    TokenLimit { limit: u64 },
    /// A prompt's confidence floor, breached while it streamed.
    ConfidenceFloor { floor: f64 },
    /// A `try ... timeout` whose time ran out and nothing caught.
    Timeout { milliseconds: u64 },
    /// An action called with a `Caller` that lacks what its `requires`
    /// declares (shared actions).
    InsufficientAuthority,
    /// A request that ran past the time limit its server, route or action
    /// declares (`timeout: 30s`), in the words of
    /// [`crate::request_limit`].
    RequestLate { seconds: u64 },
}

impl TypedStop {
    /// The HTTP status an ordinary route answers the stop with.
    pub fn status(&self) -> u16 {
        match self {
            TypedStop::Timeout { .. } => 504,
            TypedStop::InsufficientAuthority => 403,
            TypedStop::RequestLate { .. } => crate::request_limit::LATE_STATUS,
            _ => 500,
        }
    }

    /// The stop's public code.
    pub fn code(&self) -> &'static str {
        match self {
            TypedStop::Budget { .. } => "budget_exceeded",
            TypedStop::TokenLimit { .. } => "token_limit_exceeded",
            TypedStop::ConfidenceFloor { .. } => "confidence_below_floor",
            TypedStop::Timeout { .. } => "handler_timeout",
            TypedStop::InsufficientAuthority => "insufficient_authority",
            TypedStop::RequestLate { .. } => crate::request_limit::LATE_CODE,
        }
    }

    /// The stop's public sentence, holding only the number the program
    /// declared.
    pub fn detail(&self) -> String {
        match self {
            TypedStop::Budget { budget } => format!("the stream reached its declared ${budget:.4} budget"),
            TypedStop::TokenLimit { limit } => format!("the stream reached its declared limit of {limit} tokens"),
            TypedStop::ConfidenceFloor { floor } => format!("the stream's confidence fell below its declared floor of {floor:.3}"),
            TypedStop::Timeout { milliseconds } => timeout_detail(u128::from(*milliseconds)),
            TypedStop::InsufficientAuthority => "an action this request called requires authority the caller does not hold".to_string(),
            TypedStop::RequestLate { seconds } => crate::request_limit::late_sentence(*seconds),
        }
    }
}
