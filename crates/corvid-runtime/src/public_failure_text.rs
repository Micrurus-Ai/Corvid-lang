//! The codes and sentences of the public failure answers a native route
//! runner writes itself. `corvid_driver::public_failure` maps a handler's
//! error to its answer for both servers and builds these answers from
//! here, so a route runner and `corvid serve` send the same words (native
//! route handlers NR-4).

/// A failure the mapping has no more specific code for.
pub const HANDLER_FAILED: (&str, &str) = ("handler_failed", "the request handler failed; the server log has the details");

/// A stream item that did not encode as the route's declared item type.
pub const UNENCODABLE_ITEM: (&str, &str) = ("unencodable_item", "a stream item did not match the route's declared item type");
