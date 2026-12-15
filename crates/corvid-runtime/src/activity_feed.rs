//! The answers a person's activity feed gives: `GET /__activity` and
//! `GET /__activity/<id>`.
//!
//! `corvid serve` and a built server's route runner both answer the feed
//! from here, so a person reads the same record of what they and their
//! assistants did whichever server runs the program. Each server checks the
//! caller's session itself, then asks for the answer with the verified
//! tenant and person. An answer is always JSON and always the person's own,
//! sent with [`CACHE_CONTROL`].

use std::collections::HashMap;

use serde_json::json;

use crate::activity::ActivityStore;

/// The `Cache-Control` every feed answer is sent with: it is one person's.
pub const CACHE_CONTROL: &str = "private, no-store";

/// How many entries a list answers when the caller names no `limit`.
pub const DEFAULT_LISTED: usize = 50;

/// One feed answer: its status and its JSON body.
#[derive(Debug, Clone, PartialEq)]
pub struct FeedAnswer {
    pub status: u16,
    pub body: serde_json::Value,
}

/// What a list was asked for: `?limit=N&before=<id>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListQuery {
    pub limit: Option<usize>,
    pub before: Option<String>,
}

impl ListQuery {
    /// The query from its decoded values by name. A `limit` that is not a
    /// whole number is refused as any other query field is, `400
    /// invalid_query` naming it. A name the feed does not read is ignored.
    pub fn from_values(given: &HashMap<String, Vec<String>>) -> Result<Self, FeedAnswer> {
        let first = |name: &str| given.get(name).and_then(|values| values.first());
        let limit = match first("limit") {
            None => None,
            Some(text) => Some(text.parse::<usize>().map_err(|_| FeedAnswer {
                status: 400,
                body: json!({
                    "error": "invalid_query",
                    "detail": corvid_public_json::request_text::field_text_refused("query", "limit", &format!("`{text}` is not a whole number")),
                }),
            })?),
        };
        Ok(Self { limit, before: first("before").cloned() })
    }
}

/// `GET /__activity`: the person's own calls, newest first.
pub fn list(store: &ActivityStore, tenant_id: &str, actor_id: &str, query: &ListQuery) -> FeedAnswer {
    match store.list(tenant_id, actor_id, query.limit.unwrap_or(DEFAULT_LISTED), query.before.as_deref()) {
        Ok(entries) => FeedAnswer { status: 200, body: json!({ "activity": entries }) },
        Err(error) => store_failure(error),
    }
}

/// `GET /__activity/<id>`: one of the person's own calls. Anyone else's is
/// not found, as one that does not exist is.
pub fn get(store: &ActivityStore, tenant_id: &str, actor_id: &str, id: &str) -> FeedAnswer {
    match store.get(id, tenant_id, actor_id) {
        Ok(Some(entry)) => FeedAnswer { status: 200, body: json!(entry) },
        Ok(None) => unknown_activity(),
        Err(error) => store_failure(error),
    }
}

/// The answer for an entry that does not exist or is someone else's.
pub fn unknown_activity() -> FeedAnswer {
    FeedAnswer { status: 404, body: json!({ "error": "unknown_activity" }) }
}

/// The answer when the store cannot be read. The reason goes to the
/// server's log, never to the caller.
pub fn store_failure(error: crate::errors::RuntimeError) -> FeedAnswer {
    eprintln!("corvid: the activity store failed: {error}");
    FeedAnswer { status: 500, body: json!({ "error": "activity_unavailable" }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{ActivityRequest, RequestedBy};

    fn store_with(calls: usize) -> ActivityStore {
        let store = ActivityStore::in_memory().unwrap();
        for index in 0..calls {
            store
                .record(&ActivityRequest {
                    tenant_id: "acme".into(),
                    actor_id: "ada".into(),
                    action: "rename".into(),
                    requested_by: RequestedBy::Person,
                    inputs: json!({ "card": index }),
                    requested_ms: index as u64,
                })
                .unwrap();
        }
        store
    }

    fn values(pairs: &[(&str, &str)]) -> HashMap<String, Vec<String>> {
        let mut given: HashMap<String, Vec<String>> = HashMap::new();
        for (name, value) in pairs {
            given.entry(name.to_string()).or_default().push(value.to_string());
        }
        given
    }

    #[test]
    fn a_list_is_the_persons_own_newest_first() {
        let store = store_with(3);
        let answer = list(&store, "acme", "ada", &ListQuery::default());
        assert_eq!(answer.status, 200);
        let ids: Vec<&str> = answer.body["activity"].as_array().unwrap().iter().map(|entry| entry["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["a3", "a2", "a1"]);
        assert_eq!(list(&store, "acme", "grace", &ListQuery::default()).body, json!({ "activity": [] }));
    }

    #[test]
    fn a_list_reads_its_limit_and_where_to_start() {
        let store = store_with(3);
        let query = ListQuery::from_values(&values(&[("limit", "1"), ("before", "a3"), ("other", "x")])).unwrap();
        assert_eq!(query, ListQuery { limit: Some(1), before: Some("a3".into()) });
        let answer = list(&store, "acme", "ada", &query);
        assert_eq!(answer.body["activity"].as_array().unwrap().len(), 1);
        assert_eq!(answer.body["activity"][0]["id"], "a2");
    }

    #[test]
    fn a_limit_that_is_not_a_number_is_refused_by_name() {
        let refused = ListQuery::from_values(&values(&[("limit", "many")])).unwrap_err();
        assert_eq!(refused.status, 400);
        assert_eq!(refused.body, json!({ "error": "invalid_query", "detail": "query param `limit`: `many` is not a whole number" }));
    }

    #[test]
    fn another_persons_entry_is_not_found() {
        let store = store_with(1);
        assert_eq!(get(&store, "acme", "ada", "a1").status, 200);
        assert_eq!(get(&store, "acme", "grace", "a1"), unknown_activity());
        assert_eq!(get(&store, "other", "ada", "a1"), unknown_activity());
        assert_eq!(get(&store, "acme", "ada", "a9"), unknown_activity());
    }
}
