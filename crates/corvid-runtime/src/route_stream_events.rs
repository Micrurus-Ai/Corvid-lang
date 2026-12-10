//! The events a route that serves a stream answers with, as Server-Sent
//! Events, in the one protocol both tiers read
//! (`docs/proposals/stream-failures.md`, part 2):
//!
//! | event       | data                                   | when                |
//! | ----------- | -------------------------------------- | ------------------- |
//! | `chunk`     | the item's public JSON                 | each item           |
//! | `completed` | `null`                                 | the stream ended    |
//! | `failed`    | `{"error": code, "detail": sentence}`  | a terminal failure  |
//!
//! `corvid serve` sends them through axum, and a built server's route runner
//! writes them itself (native route handlers NR-4); both take the names from
//! here.

/// The event for one item.
pub const CHUNK: &str = "chunk";
/// The event for the normal end of a stream.
pub const COMPLETED: &str = "completed";
/// The event for a terminal failure.
pub const FAILED: &str = "failed";

/// One event as it travels: `event: <name>`, `data: <data>` and a blank
/// line. `data` is one line of JSON, which never holds a line break.
pub fn frame(event: &str, data: &str) -> String {
    format!("event: {event}\ndata: {data}\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_its_name_its_data_and_a_blank_line() {
        assert_eq!(frame(CHUNK, r#"{"n":1}"#), "event: chunk\ndata: {\"n\":1}\n\n");
        assert_eq!(frame(COMPLETED, "null"), "event: completed\ndata: null\n\n");
    }
}
