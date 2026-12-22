//! Retried action calls answer once: the kept answers behind
//! `Idempotency-Key` on `POST /actions/<name>`, one store both servers use.
//!
//! A server that declares `retries answered for: <duration>` keeps each
//! call's answer, by person, action and key, for that long. A retry with
//! the same key and the same input gets the kept answer and the action does
//! not run again; the same key with another input, or while the first call
//! still runs, is refused. Kept beside the activity history in the data
//! directory, so a restart keeps them; in memory otherwise.

use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

/// How long a call may stay unanswered before its key is free again: a
/// request that never finished (the server stopped mid-call) must not hold
/// its key for the whole declared time.
const UNFINISHED_AFTER_MS: u64 = 10 * 60 * 1000;

/// A kept answer: its status, the headers a client reads, and its body.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptAnswer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// What a call with a key finds.
#[derive(Debug, PartialEq)]
pub enum Arrival {
    /// The first call with this key: run it, then [`AnsweredCalls::answer`].
    First,
    /// A retry: give back this answer without running the action.
    Answered(KeptAnswer),
    /// The same key with another input.
    KeyReused,
    /// The first call with this key still runs.
    StillRunning,
}

pub struct AnsweredCalls {
    conn: Mutex<Connection>,
    kept_ms: u64,
}

impl AnsweredCalls {
    pub fn open(path: Option<&std::path::Path>, kept_ms: u64) -> Result<Self, String> {
        let conn = match path {
            Some(path) => Connection::open(path),
            None => Connection::open_in_memory(),
        }
        .map_err(|e| e.to_string())?;
        // Another process's call holds the store for one short transaction;
        // wait for it rather than refuse.
        conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "create table if not exists answered_calls (
                actor_id text not null,
                action text not null,
                key text not null,
                input_hash text not null,
                started_ms integer not null,
                status integer,
                headers text,
                body blob,
                primary key (actor_id, action, key)
             );",
        )
        .map_err(|e| e.to_string())?;
        Ok(Self { conn: Mutex::new(conn), kept_ms })
    }

    /// Record a call's arrival, or say what an earlier one with its key
    /// left. An answer older than the declared time, and a call unanswered
    /// for too long, no longer hold the key.
    ///
    /// One immediate transaction: the look and the claim are one step, so
    /// of several calls with one key arriving at once, through this store
    /// or another process's connection to the same file, exactly one is
    /// the first.
    pub fn arrive(&self, actor: &str, action: &str, key: &str, input_hash: &str, now_ms: u64) -> Result<Arrival, String> {
        let mut held = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let conn = held.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
        let found: Option<(String, i64, Option<i64>, Option<String>, Option<Vec<u8>>)> = conn
            .query_row(
                "select input_hash, started_ms, status, headers, body from answered_calls where actor_id = ?1 and action = ?2 and key = ?3",
                params![actor, action, key],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some((hash, started, status, headers, body)) = found {
            let age = now_ms.saturating_sub(started as u64);
            let stale = match status {
                Some(_) => age >= self.kept_ms,
                None => age >= UNFINISHED_AFTER_MS,
            };
            if !stale {
                if hash != input_hash {
                    return Ok(Arrival::KeyReused);
                }
                return Ok(match (status, body) {
                    // Nothing was written, so the transaction ends unchanged.
                    (Some(status), Some(body)) => Arrival::Answered(KeptAnswer {
                        status: status as u16,
                        headers: headers.and_then(|h| serde_json::from_str(&h).ok()).unwrap_or_default(),
                        body,
                    }),
                    _ => Arrival::StillRunning,
                });
            }
        }
        conn.execute(
            "insert into answered_calls (actor_id, action, key, input_hash, started_ms) values (?1, ?2, ?3, ?4, ?5)
             on conflict(actor_id, action, key) do update set input_hash = excluded.input_hash, started_ms = excluded.started_ms, status = null, headers = null, body = null",
            params![actor, action, key, input_hash, now_ms as i64],
        )
        .map_err(|e| e.to_string())?;
        conn.commit().map_err(|e| e.to_string())?;
        Ok(Arrival::First)
    }

    /// Keep the first call's answer for its retries.
    pub fn answer(&self, actor: &str, action: &str, key: &str, answer: &KeptAnswer) -> Result<(), String> {
        let headers = serde_json::to_string(&answer.headers).map_err(|e| e.to_string())?;
        self.conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .execute(
                "update answered_calls set status = ?4, headers = ?5, body = ?6 where actor_id = ?1 and action = ?2 and key = ?3",
                params![actor, action, key, answer.status as i64, headers, answer.body],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Forget answers older than the declared time.
    pub fn sweep(&self, now_ms: u64) -> Result<usize, String> {
        let before = now_ms.saturating_sub(self.kept_ms) as i64;
        self.conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .execute("delete from answered_calls where started_ms < ?1", params![before])
            .map_err(|e| e.to_string())
    }
}

/// Whether an answer's header is kept for its retries: every one but those
/// that carry a secret, a session's cookie or a credential, which a retry
/// must never be handed from a store.
pub fn keeps_header(name: &str) -> bool {
    !["set-cookie", "cookie", "authorization", "proxy-authorization"].iter().any(|secret| name.eq_ignore_ascii_case(secret))
}

/// An `Idempotency-Key` as both servers take it: 1 to 255 visible ASCII
/// characters, or `None`.
pub fn checked_key(raw: &[u8]) -> Option<String> {
    let key = std::str::from_utf8(raw).ok()?;
    (!key.is_empty() && key.len() <= 255 && key.bytes().all(|b| b.is_ascii_graphic())).then(|| key.to_string())
}

/// What a retry must repeat to get the kept answer: the call's media type
/// and its body, as one SHA-256 in hex.
pub fn input_hash(content_type: &str, body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(content_type.as_bytes());
    hasher.update(b"\n");
    hasher.update(body);
    corvid_hex::encode(&hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(body: &str) -> KeptAnswer {
        KeptAnswer { status: 200, headers: vec![("content-type".into(), "application/json".into())], body: body.as_bytes().to_vec() }
    }

    #[test]
    fn a_retry_is_answered_once_and_misuse_is_refused() {
        let calls = AnsweredCalls::open(None, 60_000).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", 0).unwrap(), Arrival::First);
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", 1).unwrap(), Arrival::StillRunning);
        calls.answer("ana", "move_card", "k1", &answer("\"moved\"")).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", 2).unwrap(), Arrival::Answered(answer("\"moved\"")));
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h2", 3).unwrap(), Arrival::KeyReused);
        assert_eq!(calls.arrive("bo", "move_card", "k1", "h1", 4).unwrap(), Arrival::First, "another person's key is their own");
        assert_eq!(calls.arrive("ana", "archive", "k1", "h1", 5).unwrap(), Arrival::First, "keys are kept per action");
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", 60_000).unwrap(), Arrival::First, "an answer older than the declared time is gone");
    }

    #[test]
    fn an_unfinished_call_frees_its_key_and_a_sweep_forgets_old_answers() {
        let calls = AnsweredCalls::open(None, 24 * 60 * 60 * 1000).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", 0).unwrap(), Arrival::First);
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", UNFINISHED_AFTER_MS).unwrap(), Arrival::First, "a call that never finished frees its key");
        calls.answer("ana", "move_card", "k1", &answer("1")).unwrap();
        assert_eq!(calls.sweep(UNFINISHED_AFTER_MS + 24 * 60 * 60 * 1000 + 1).unwrap(), 1);
    }

    #[test]
    fn calls_from_separate_connections_with_one_key_run_once() {
        // A built server answers each request in its own process, each
        // with its own connection to the store: a key arriving on several
        // at once must still be the first call exactly once.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        AnsweredCalls::open(Some(&path), 60_000).unwrap();
        const CALLERS: usize = 8;
        for round in 0..40 {
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(CALLERS));
            let firsts: usize = (0..CALLERS)
                .map(|_| {
                    let (barrier, path) = (barrier.clone(), path.clone());
                    std::thread::spawn(move || {
                        let calls = AnsweredCalls::open(Some(&path), 60_000).unwrap();
                        barrier.wait();
                        calls.arrive("ana", "move_card", &format!("k{round}"), "h1", 0).unwrap() == Arrival::First
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|caller| usize::from(caller.join().unwrap()))
                .sum();
            assert_eq!(firsts, 1, "round {round}: {firsts} callers ran the action");
        }
    }

    #[test]
    fn no_header_that_carries_a_secret_is_kept() {
        for secret in ["Set-Cookie", "cookie", "Authorization", "proxy-authorization"] {
            assert!(!keeps_header(secret), "{secret}");
        }
        for kept in ["content-type", "location", "corvid-run"] {
            assert!(keeps_header(kept), "{kept}");
        }
    }
}
