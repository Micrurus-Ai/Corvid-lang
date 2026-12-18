//! What an approved request returned, kept so the person who asked can
//! read it (`docs/proposals/the-requester-reads-what-their-request-returned.md`).
//!
//! The reviewer's approve call runs the held request, so the reviewer is
//! the one answered with its result. The person who asked polls
//! `GET /__approvals/<id>` and used to read `approved` and nothing more.
//! The answer the reviewer was sent is kept here, under the approval's id,
//! and that read carries it.
//!
//! It lives where the held request lived: in memory for an app with no
//! data directory, on disk beside the approval queue for one that has it.
//! It is kept until a time the caller names, and a result over
//! [`LARGEST_KEPT`] is not kept at all; the read says which.
//!
//! The store is shared by both servers: `corvid serve` and a built
//! server's runner keep and read results in the same file.

use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

/// The largest answer kept, as its JSON text. A request that answers more
/// is not one to hold for an approval and poll for.
pub const LARGEST_KEPT: usize = 1024 * 1024;

/// One approved request's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptResult {
    /// The entry point that ran, so its rule can be checked again when the
    /// result is read.
    pub agent: String,
    /// `result`, and `result_kind` when the request answers a page; absent
    /// when the answer was too large to keep, or once its time has passed.
    pub answer: Option<serde_json::Value>,
    pub too_large: bool,
    pub kept_until_ms: u64,
}

/// What a reader is told about the result of an approved request.
#[derive(Clone, Debug, PartialEq)]
pub enum Kept {
    /// The answer, still within its time.
    Answer { agent: String, answer: serde_json::Value },
    /// It was kept until this time and is gone.
    Gone { kept_until_ms: u64 },
    /// It was too large to keep.
    TooLarge,
}

pub struct ApprovedResults {
    memory: Mutex<HashMap<String, KeptResult>>,
    disk: Option<Mutex<Connection>>,
}

impl ApprovedResults {
    pub fn in_memory() -> Self {
        Self { memory: Mutex::default(), disk: None }
    }

    /// The store in `dir`, beside the approval queue and the held requests.
    pub fn open(dir: &Path) -> Result<Self, String> {
        let path = dir.join("approved_results.sqlite");
        let conn = Connection::open(&path).map_err(|error| format!("open `{}`: {error}", path.display()))?;
        conn.execute_batch(
            "create table if not exists approved_results (
                 approval_id text primary key,
                 agent text not null,
                 answer_json text,
                 too_large integer not null,
                 kept_until_ms integer not null
             );",
        )
        .map_err(|error| format!("prepare `{}`: {error}", path.display()))?;
        Ok(Self { memory: Mutex::default(), disk: Some(Mutex::new(conn)) })
    }

    /// Keep `answer` for `approval_id` until `kept_until_ms`. An answer
    /// over [`LARGEST_KEPT`] is recorded as too large and not kept.
    pub fn keep(&self, approval_id: &str, agent: &str, answer: &serde_json::Value, kept_until_ms: u64) -> Result<(), String> {
        let text = answer.to_string();
        let fits = text.len() <= LARGEST_KEPT;
        match &self.disk {
            None => {
                self.memory.lock().unwrap().insert(
                    approval_id.to_string(),
                    KeptResult { agent: agent.to_string(), answer: fits.then(|| answer.clone()), too_large: !fits, kept_until_ms },
                );
                Ok(())
            }
            Some(disk) => disk
                .lock()
                .unwrap()
                .execute(
                    "insert or replace into approved_results (approval_id, agent, answer_json, too_large, kept_until_ms) values (?1, ?2, ?3, ?4, ?5)",
                    params![approval_id, agent, fits.then_some(text), !fits, kept_until_ms as i64],
                )
                .map(|_| ())
                .map_err(|error| format!("keep the result of `{approval_id}`: {error}")),
        }
    }

    /// What is kept for `approval_id` at `now_ms`; `None` when nothing was
    /// ever kept for it. An answer past its time is dropped here, so it is
    /// gone from the store the first time anyone asks after it.
    pub fn read(&self, approval_id: &str, now_ms: u64) -> Option<Kept> {
        let kept = match &self.disk {
            None => self.memory.lock().unwrap().get(approval_id).cloned(),
            Some(disk) => disk
                .lock()
                .unwrap()
                .query_row(
                    "select agent, answer_json, too_large, kept_until_ms from approved_results where approval_id = ?1",
                    params![approval_id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, bool>(2)?, row.get::<_, i64>(3)?)),
                )
                .optional()
                .ok()
                .flatten()
                .map(|(agent, answer, too_large, until)| KeptResult {
                    agent,
                    answer: answer.and_then(|text| serde_json::from_str(&text).ok()),
                    too_large,
                    kept_until_ms: until.max(0) as u64,
                }),
        }?;
        if kept.too_large {
            return Some(Kept::TooLarge);
        }
        if now_ms >= kept.kept_until_ms && kept.answer.is_some() {
            self.drop_answer(approval_id);
        }
        Some(match kept.answer {
            Some(answer) if now_ms < kept.kept_until_ms => Kept::Answer { agent: kept.agent, answer },
            _ => Kept::Gone { kept_until_ms: kept.kept_until_ms },
        })
    }

    fn drop_answer(&self, approval_id: &str) {
        match &self.disk {
            None => {
                if let Some(kept) = self.memory.lock().unwrap().get_mut(approval_id) {
                    kept.answer = None;
                }
            }
            Some(disk) => {
                let _ = disk.lock().unwrap().execute("update approved_results set answer_json = null where approval_id = ?1", params![approval_id]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn each_store(check: impl Fn(&ApprovedResults)) {
        check(&ApprovedResults::in_memory());
        let dir = tempfile::tempdir().unwrap();
        check(&ApprovedResults::open(dir.path()).unwrap());
    }

    #[test]
    fn an_answer_is_read_back_until_its_time_and_is_then_gone_from_the_store() {
        each_store(|store| {
            assert_eq!(store.read("ap_1", 0), None, "nothing was kept");
            let answer = serde_json::json!({"result": {"refund": 42}});
            store.keep("ap_1", "issue_refund", &answer, 1_000).unwrap();
            assert_eq!(store.read("ap_1", 999), Some(Kept::Answer { agent: "issue_refund".into(), answer: answer.clone() }));
            assert_eq!(store.read("ap_1", 1_000), Some(Kept::Gone { kept_until_ms: 1_000 }));
            // Gone from the store, not only from the answer: an earlier clock does not bring it back.
            assert_eq!(store.read("ap_1", 0), Some(Kept::Gone { kept_until_ms: 1_000 }));
        });
    }

    #[test]
    fn an_answer_too_large_is_not_kept_and_the_reader_is_told() {
        each_store(|store| {
            let large = serde_json::json!({"result": "x".repeat(LARGEST_KEPT)});
            store.keep("ap_2", "export", &large, 1_000).unwrap();
            assert_eq!(store.read("ap_2", 10), Some(Kept::TooLarge));
        });
    }

    #[test]
    fn a_result_on_disk_survives_the_store_being_opened_again() {
        let dir = tempfile::tempdir().unwrap();
        let answer = serde_json::json!({"result": "Ticket 7 refunded"});
        ApprovedResults::open(dir.path()).unwrap().keep("ap_3", "refund", &answer, 5_000).unwrap();
        assert_eq!(ApprovedResults::open(dir.path()).unwrap().read("ap_3", 10), Some(Kept::Answer { agent: "refund".into(), answer }));
    }
}
