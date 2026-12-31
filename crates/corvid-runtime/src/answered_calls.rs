//! Retried action calls answer once: the kept answers behind
//! `Idempotency-Key` on `POST /actions/<name>`, one store both servers use.
//!
//! A server that declares `retries answered for: <duration>` keeps each
//! call's answer, by person, action and key, for that long. A retry with
//! the same key and the same input gets the kept answer and the action does
//! not run again; the same key with another input, or while the first call
//! still runs, is refused. Kept beside the activity history in the data
//! directory, so a restart keeps them; in memory otherwise.
//!
//! The store is one file that several connections write: each request of a
//! built server is a process with its own, and two servers may share a data
//! directory. Each waits its turn (`crate::sqlite_writes`). When the store
//! stays busy for longer than a call waits, the call is refused before it
//! runs ([`RetryRefusal::StoreBusy`]) and can be sent again; an answer is
//! kept with more patience ([`KEEP_TRIES`]), because its call has run.

use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

/// How many sayings a call that has not answered may miss before it is
/// judged stopped part way: a server that stopped or crashed mid-call
/// writes nothing, and its calls stop saying they still run. A call that
/// still runs says so every [`STILL_RUNNING_EVERY`] ([`AnsweredCalls::still_running`]),
/// so however long it runs, it is never judged stopped; three sayings let
/// a store that is busy for a while, or a machine that sleeps briefly,
/// miss two.
const SILENT_SAYINGS: u32 = 3;

/// How often a call that still runs says so: a call silent for
/// [`SILENT_SAYINGS`] of these is judged stopped part way.
pub const STILL_RUNNING_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// The code of the answer kept for a call that stopped before it answered
/// ([`stopped_part_way`]), the same on both servers.
pub const STOPPED_PART_WAY: &str = "call_stopped_part_way";

/// The answer kept, under its key, for a first call that stopped before it
/// answered: its caller left, or its server stopped or crashed. The call
/// may have done part of its work, so a retry with the key is told so and
/// nothing runs again under it; running the action again takes a new key,
/// sent after looking at what the first call did. `run` names the first
/// call's run, whose activity and trace say what it did, when it is known.
pub fn stopped_part_way(run: Option<&str>) -> KeptAnswer {
    let mut body = serde_json::json!({
        "error": STOPPED_PART_WAY,
        "detail": "the first call with this key stopped before it answered, and may have done part of its work; look at what it did before you send it again with a new key",
    });
    if let Some(run) = run {
        body["run"] = serde_json::Value::String(run.to_string());
    }
    KeptAnswer {
        status: 409,
        headers: vec![("content-type".into(), "application/json".into())],
        body: serde_json::to_vec(&body).expect("a JSON value is written"),
    }
}

/// How many times an answer is offered to a busy store, each time waiting
/// as long as a connection waits (`crate::sqlite_writes::BUSY_TIMEOUT`),
/// before it is reported as not kept. The call has run by then, so its
/// answer is worth more waiting than a call that has not started.
pub const KEEP_TRIES: u32 = 6;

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
    /// The same key with another input. A key whose call stopped part way
    /// is held too: another input needs a new key.
    KeyReused,
    /// The first call with this key still runs.
    StillRunning,
}

/// Why the store could not be read or written. Nothing was written by the
/// step that failed.
#[derive(Debug, PartialEq)]
pub enum StoreProblem {
    /// Another connection held the store for longer than this one waits.
    /// The same step can be tried again.
    Busy,
    /// Anything else, in the store's own words.
    Failed(String),
}

impl std::fmt::Display for StoreProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => write!(
                f,
                "the store that keeps answers for retried calls stayed busy for more than {} seconds",
                crate::sqlite_writes::BUSY_TIMEOUT.as_secs()
            ),
            Self::Failed(problem) => f.write_str(problem),
        }
    }
}

fn problem(error: rusqlite::Error) -> StoreProblem {
    if crate::sqlite_writes::is_busy(&error) {
        StoreProblem::Busy
    } else {
        StoreProblem::Failed(error.to_string())
    }
}

pub struct AnsweredCalls {
    conn: Mutex<Connection>,
    kept_ms: u64,
    still_running_every: std::time::Duration,
}

impl AnsweredCalls {
    pub fn open(path: Option<&std::path::Path>, kept_ms: u64) -> Result<Self, StoreProblem> {
        let conn = match path {
            Some(path) => Connection::open(path),
            None => Connection::open_in_memory(),
        }
        .map_err(problem)?;
        // Made by one opener at a time, and from here on the connection
        // waits for another's write rather than be refused.
        crate::sqlite_schema::prepare(&conn, |conn| {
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
            )?;
            // When a call that has not answered was last heard from
            // running; a store made before it lacks it, and its calls were
            // last heard from when they arrived.
            crate::sqlite_schema::add_column_if_missing(conn, "answered_calls", "seen_ms", "integer")?;
            // The first call's run, named by the answer kept if it stops
            // part way; unknown in a store made before it.
            crate::sqlite_schema::add_column_if_missing(conn, "answered_calls", "run", "text")?;
            // Whether the kept answer is the one kept for a call that
            // stopped part way, which the call's own answer replaces if it
            // comes after all ([`AnsweredCalls::answer`]).
            crate::sqlite_schema::add_column_if_missing(conn, "answered_calls", "stopped", "integer")
        })
        .map_err(problem)?;
        Ok(Self { conn: Mutex::new(conn), kept_ms, still_running_every: STILL_RUNNING_EVERY })
    }

    /// Have a call that still runs say so every `every` in place of every
    /// [`STILL_RUNNING_EVERY`]: given only by a run made for tests, from
    /// its honoured test switch (`crate::test_switches::Honoured::still_running_every`).
    pub fn saying_still_running_every(mut self, every: Option<std::time::Duration>) -> Self {
        if let Some(every) = every {
            self.still_running_every = every;
        }
        self
    }

    /// How often a call that still runs says so ([`Self::still_running`]).
    pub fn still_running_every(&self) -> std::time::Duration {
        self.still_running_every
    }

    /// How long a call that has not answered may be silent before it is
    /// judged stopped part way: [`SILENT_SAYINGS`] of its sayings.
    fn silent_after_ms(&self) -> u64 {
        u64::try_from(self.still_running_every.as_millis()).unwrap_or(u64::MAX).saturating_mul(u64::from(SILENT_SAYINGS))
    }

    /// Record a call's arrival, or say what an earlier one with its key
    /// left. An answer older than the declared time no longer holds the
    /// key. A first call that has not answered and has been silent for
    /// [`SILENT_SAYINGS`] sayings is judged stopped part way here: its
    /// [`stopped_part_way`] answer is kept, and this call is given it.
    ///
    /// One transaction that takes its turn to write before it looks
    /// (`crate::sqlite_writes::begin`): the look and the claim are one
    /// step, so of several calls with one key arriving at once, through
    /// this store or another process's connection to the same file,
    /// exactly one is the first. [`StoreProblem::Busy`] says the store
    /// stayed busy for the whole wait: nothing was recorded, and the call
    /// must not run as the first.
    ///
    /// `run` is the first call's run, when the server records it: the
    /// answer kept if the call stops part way names it.
    pub fn arrive(&self, actor: &str, action: &str, key: &str, input_hash: &str, run: Option<&str>, now_ms: u64) -> Result<Arrival, StoreProblem> {
        let mut held = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let conn = crate::sqlite_writes::begin(&mut held).map_err(problem)?;
        type Found = (String, i64, Option<i64>, Option<String>, Option<Vec<u8>>, i64, Option<String>);
        let found: Option<Found> = conn
            .query_row(
                "select input_hash, started_ms, status, headers, body, coalesce(seen_ms, started_ms), run from answered_calls where actor_id = ?1 and action = ?2 and key = ?3",
                params![actor, action, key],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            )
            .optional()
            .map_err(problem)?;
        if let Some((hash, started, status, headers, body, seen, run)) = found {
            let held = match status {
                // An answer, the one kept for a stopped call included, holds
                // the key for the declared time.
                Some(_) => now_ms.saturating_sub(started as u64) < self.kept_ms,
                // A call that has not answered holds it while it runs.
                None => true,
            };
            if held {
                if hash != input_hash {
                    return Ok(Arrival::KeyReused);
                }
                return match (status, body) {
                    // Nothing was written, so the transaction ends unchanged.
                    (Some(status), Some(body)) => Ok(Arrival::Answered(KeptAnswer {
                        status: status as u16,
                        headers: headers.and_then(|h| serde_json::from_str(&h).ok()).unwrap_or_default(),
                        body,
                    })),
                    _ if now_ms.saturating_sub(seen as u64) < self.silent_after_ms() => Ok(Arrival::StillRunning),
                    // Silent for the whole wait: its server stopped or
                    // crashed mid-call. The judgement is kept in this
                    // transaction, so of retries arriving at once one writes
                    // it and each is given it.
                    _ => {
                        let stopped = stopped_part_way(run.as_deref());
                        keep(&conn, actor, action, key, &stopped, Kept::Stopped(now_ms)).map_err(problem)?;
                        conn.commit().map_err(problem)?;
                        Ok(Arrival::Answered(stopped))
                    }
                };
            }
        }
        conn.execute(
            "insert into answered_calls (actor_id, action, key, input_hash, started_ms, run) values (?1, ?2, ?3, ?4, ?5, ?6)
             on conflict(actor_id, action, key) do update set input_hash = excluded.input_hash, started_ms = excluded.started_ms, seen_ms = null, status = null, headers = null, body = null, run = excluded.run, stopped = null",
            params![actor, action, key, input_hash, now_ms as i64, run],
        )
        .map_err(problem)?;
        conn.commit().map_err(problem)?;
        Ok(Arrival::First)
    }

    /// Keep the first call's answer for its retries. A busy store is
    /// offered the answer [`KEEP_TRIES`] times before this gives up: the
    /// call has run, and an answer not kept leaves its key held as still
    /// running until the call is judged stopped part way.
    ///
    /// A call judged stopped because it went silent, on a machine that
    /// slept or a store busy for three sayings, may answer after all: its
    /// answer replaces the one kept for its stopping, so a later retry
    /// learns what it did. A call's own answer is never replaced.
    pub fn answer(&self, actor: &str, action: &str, key: &str, answer: &KeptAnswer, now_ms: u64) -> Result<(), StoreProblem> {
        self.keep_with_patience(actor, action, key, answer, Kept::Answered(now_ms))
    }

    /// Keep the answer for a first call that stopped before it answered
    /// because the server stopped it: its caller left. `run` is the call's
    /// run, which the kept answer names, and the answer is kept for the
    /// declared time from `now_ms`. A call that has answered keeps its own
    /// answer.
    pub fn stopped(&self, call: &KeptCall, run: Option<&str>, now_ms: u64) -> Result<(), StoreProblem> {
        self.keep_with_patience(&call.actor, &call.action, &call.key, &stopped_part_way(run), Kept::Stopped(now_ms))
    }

    fn keep_with_patience(&self, actor: &str, action: &str, key: &str, answer: &KeptAnswer, kept: Kept) -> Result<(), StoreProblem> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut tries = 0;
        loop {
            tries += 1;
            match keep(&conn, actor, action, key, answer, kept) {
                Ok(()) => return Ok(()),
                Err(error) if crate::sqlite_writes::is_busy(&error) && tries < KEEP_TRIES => continue,
                Err(error) => return Err(problem(error)),
            }
        }
    }

    /// Say that `call`, the first call with its key, still runs, so its key
    /// stays its own: called every [`STILL_RUNNING_EVERY`] while it runs. A
    /// call that has answered, or was judged stopped, is left as it is.
    pub fn still_running(&self, call: &KeptCall, now_ms: u64) -> Result<(), StoreProblem> {
        self.conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .execute(
                "update answered_calls set seen_ms = ?4 where actor_id = ?1 and action = ?2 and key = ?3 and status is null",
                params![call.actor, call.action, call.key, now_ms as i64],
            )
            .map(|_| ())
            .map_err(problem)
    }

    /// Forget what no longer holds its key, by the rule [`Self::arrive`]
    /// reads: an answer, a stopping's included, older than the declared
    /// time. A call still running keeps its row however long ago it
    /// arrived, so a retry while it runs is told it still runs and does
    /// not run it again. A call that has not answered and has been silent
    /// for the silent wait is judged stopped part way here, as a retry
    /// would judge it, and its stopping is kept for the declared time from
    /// now: forgetting it would let a retry run the action again.
    ///
    /// One transaction, so a retry arriving meanwhile sees the call either
    /// still unjudged or judged, never gone.
    pub fn sweep(&self, now_ms: u64) -> Result<usize, StoreProblem> {
        // A row is stale when its age reaches the limit, as `arrive` reads
        // it; before that much time has passed, none is.
        let stale_up_to = |limit: u64| now_ms.checked_sub(limit).map_or(-1, |at| at as i64);
        let (answered_before, silent_before) = (stale_up_to(self.kept_ms), stale_up_to(self.silent_after_ms()));
        let mut held = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let conn = crate::sqlite_writes::begin(&mut held).map_err(problem)?;
        let silent: Vec<(String, String, String, Option<String>)> = conn
            .prepare("select actor_id, action, key, run from answered_calls where status is null and coalesce(seen_ms, started_ms) <= ?1")
            .and_then(|mut found| {
                found
                    .query_map(params![silent_before], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
                    .collect()
            })
            .map_err(problem)?;
        for (actor, action, key, run) in &silent {
            keep(&conn, actor, action, key, &stopped_part_way(run.as_deref()), Kept::Stopped(now_ms)).map_err(problem)?;
        }
        let forgotten = conn
            .execute("delete from answered_calls where status is not null and started_ms <= ?1", params![answered_before])
            .map_err(problem)?;
        conn.commit().map_err(problem)?;
        Ok(forgotten)
    }
}

/// What an answer is kept for, and the time the declared time counts
/// from.
#[derive(Clone, Copy)]
enum Kept {
    /// The call's own answer, given at this time.
    Answered(u64),
    /// The call's stopping, judged at this time.
    Stopped(u64),
}

/// Write `answer` under a first call's key, kept for the declared time from
/// when it was given or judged: a call may have arrived long before. A
/// call's own answer is kept where none is, or where the one kept is for its
/// stopping. A stopping is kept only where no answer is.
fn keep(conn: &Connection, actor: &str, action: &str, key: &str, answer: &KeptAnswer, kept: Kept) -> rusqlite::Result<()> {
    let headers = serde_json::to_string(&answer.headers).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    let (kept_from, stopped, replaces) = match kept {
        Kept::Answered(at) => (at, 0, "(status is null or stopped = 1)"),
        Kept::Stopped(at) => (at, 1, "status is null"),
    };
    conn.execute(
        &format!("update answered_calls set status = ?4, headers = ?5, body = ?6, started_ms = ?7, stopped = ?8 where actor_id = ?1 and action = ?2 and key = ?3 and {replaces}"),
        params![actor, action, key, answer.status as i64, headers, answer.body, kept_from as i64, stopped],
    )
    .map(|_| ())
}

/// The header a replayed answer carries, `true`, so a client can tell a
/// kept answer from a run.
pub const REPLAYED_HEADER: &str = "idempotent-replayed";

/// Which call's answer to keep: its person, its action and its key.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeptCall {
    pub actor: String,
    pub action: String,
    pub key: String,
}

/// What a call with an `Idempotency-Key` may do.
#[derive(Debug, PartialEq)]
pub enum Admitted {
    /// The first call with this key: run it, then keep its answer for
    /// this call ([`AnsweredCalls::answer`]).
    First(KeptCall),
    /// A retry: give back this answer, marked with [`REPLAYED_HEADER`],
    /// without running the action.
    Answered(KeptAnswer),
}

/// Why a call with an `Idempotency-Key` is refused before it runs, in the
/// words both servers answer it with.
#[derive(Debug, PartialEq)]
pub enum RetryRefusal {
    /// The action needs no sign-in, so its callers cannot be told apart.
    NeedsSignIn { action: String },
    /// The key is not 1 to 255 visible ASCII characters.
    InvalidKey,
    /// The key was used for another input to the action.
    KeyReused { action: String },
    /// The first call with the key still runs.
    StillRunning,
    /// The store stayed busy for longer than the call waits. The call was
    /// not run and nothing was kept, so it can be sent again as it is.
    StoreBusy,
    /// The store could not be read or written.
    StoreFailed(String),
    /// The action answers a stream, which is sent as it is made and not
    /// kept to be sent again.
    KeyOnAStream,
}

/// The refusal of a keyed call to an action that answers a stream: its
/// code and sentence, the same on both servers.
pub const RETRY_KEY_ON_A_STREAM: (&str, &str) = ("retry_key_on_a_stream", "a call that answers a stream cannot be retried by key; send it without `Idempotency-Key`");

/// The refusal of a keyed call that found the store busy for the whole of
/// its wait: its code and sentence, the same on both servers.
pub const STORE_BUSY: (&str, &str) = (
    "store_busy",
    "the store that keeps answers for retried calls is busy, so this call was not run; send it again with the same `Idempotency-Key`",
);

/// The refusal of a keyed call whose store could not be read or written:
/// its code and sentence, the same on both servers. The cause names tables
/// and files, so it is for the server's log ([`RetryRefusal::cause`]).
pub const STORE_FAILED: (&str, &str) = (
    "store_failed",
    "the store that keeps answers for retried calls failed, so this call was not run; the server log has the details",
);

impl From<StoreProblem> for RetryRefusal {
    fn from(problem: StoreProblem) -> Self {
        match problem {
            StoreProblem::Busy => Self::StoreBusy,
            StoreProblem::Failed(problem) => Self::StoreFailed(problem),
        }
    }
}

impl RetryRefusal {
    /// The status the refusal is answered with.
    pub fn status(&self) -> u16 {
        match self {
            Self::NeedsSignIn { .. } | Self::InvalidKey | Self::KeyOnAStream => 400,
            Self::KeyReused { .. } => 422,
            Self::StillRunning => 409,
            Self::StoreBusy => 503,
            Self::StoreFailed(_) => 500,
        }
    }

    /// What the server's log says of the refusal and its body does not: why
    /// the store failed. `None` when the caller is told everything.
    pub fn cause(&self) -> Option<&str> {
        match self {
            Self::StoreFailed(problem) => Some(problem),
            _ => None,
        }
    }

    /// The refusal's body: its code and a sentence saying what to do.
    pub fn body(&self) -> serde_json::Value {
        let (error, detail) = match self {
            Self::NeedsSignIn { action } => ("retries_need_sign_in", format!("`{action}` needs no sign-in, so a retry cannot be told apart from another caller's call")),
            Self::InvalidKey => ("invalid_idempotency_key", "an `Idempotency-Key` is 1 to 255 visible ASCII characters".to_string()),
            Self::KeyReused { action } => ("idempotency_key_reused", format!("this `Idempotency-Key` was used for another input to `{action}`; send a new key for a new call")),
            Self::StillRunning => ("retry_in_progress", "the first call with this key is still running; retry once it has answered".to_string()),
            Self::StoreBusy => (STORE_BUSY.0, STORE_BUSY.1.to_string()),
            Self::StoreFailed(_) => (STORE_FAILED.0, STORE_FAILED.1.to_string()),
            Self::KeyOnAStream => (RETRY_KEY_ON_A_STREAM.0, RETRY_KEY_ON_A_STREAM.1.to_string()),
        };
        serde_json::json!({ "error": error, "detail": detail })
    }
}

impl AnsweredCalls {
    /// Admit a call to `action` that carries the key `raw_key`, by the
    /// person `actor` (`None` when the action needs no sign-in), with the
    /// input `body` sent as `content_type`: the one decision both servers
    /// make, in the order `corvid serve` has always made it. `run` is the
    /// call's run when the server records it ([`Self::arrive`]).
    pub fn admit(&self, actor: Option<&str>, action: &str, raw_key: &[u8], content_type: &str, body: &[u8], run: Option<&str>, now_ms: u64) -> Result<Admitted, RetryRefusal> {
        let Some(actor) = actor else { return Err(RetryRefusal::NeedsSignIn { action: action.to_string() }) };
        let Some(key) = checked_key(raw_key) else { return Err(RetryRefusal::InvalidKey) };
        match self.arrive(actor, action, &key, &input_hash(content_type, body), run, now_ms).map_err(RetryRefusal::from)? {
            Arrival::First => Ok(Admitted::First(KeptCall { actor: actor.to_string(), action: action.to_string(), key })),
            Arrival::Answered(kept) => Ok(Admitted::Answered(kept)),
            Arrival::KeyReused => Err(RetryRefusal::KeyReused { action: action.to_string() }),
            Arrival::StillRunning => Err(RetryRefusal::StillRunning),
        }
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
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 0).unwrap(), Arrival::First);
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 1).unwrap(), Arrival::StillRunning);
        calls.answer("ana", "move_card", "k1", &answer("\"moved\""), 1).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 2).unwrap(), Arrival::Answered(answer("\"moved\"")));
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h2", None, 3).unwrap(), Arrival::KeyReused);
        assert_eq!(calls.arrive("bo", "move_card", "k1", "h1", None, 4).unwrap(), Arrival::First, "another person's key is their own");
        assert_eq!(calls.arrive("ana", "archive", "k1", "h1", None, 5).unwrap(), Arrival::First, "keys are kept per action");
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 60_001).unwrap(), Arrival::First, "an answer given longer ago than the declared time is gone");
    }

    const MINUTE: u64 = 60 * 1000;
    /// How long a call may be silent before it is judged stopped, at the
    /// saying every minute servers use.
    const SILENT: u64 = SILENT_SAYINGS as u64 * MINUTE;

    fn ana() -> KeptCall {
        KeptCall { actor: "ana".into(), action: "pay".into(), key: "k1".into() }
    }

    fn body_of(arrival: Arrival) -> serde_json::Value {
        let Arrival::Answered(kept) = arrival else { panic!("{arrival:?}") };
        serde_json::from_slice(&kept.body).unwrap()
    }

    /// A call whose server stopped or crashed says nothing more. A retry
    /// after three missed sayings is told the first call stopped part way,
    /// naming its run, and nothing runs again under the key, however often
    /// it is retried, for the declared time. Before, the key was free after
    /// ten minutes and the retry ran the action a second time.
    #[test]
    fn a_silent_call_is_judged_stopped_part_way_and_nothing_runs_again_under_its_key() {
        let day = 24 * 60 * MINUTE;
        let calls = AnsweredCalls::open(None, day).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", Some("run-1"), 0).unwrap(), Arrival::First);
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, SILENT - 1).unwrap(), Arrival::StillRunning);
        let told = calls.arrive("ana", "pay", "k1", "h1", None, SILENT).unwrap();
        assert_eq!(told, Arrival::Answered(stopped_part_way(Some("run-1"))));
        let body = body_of(told);
        assert_eq!(body["error"], STOPPED_PART_WAY);
        assert_eq!(body["run"], "run-1");
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, SILENT + day - 1).unwrap(), Arrival::Answered(stopped_part_way(Some("run-1"))), "kept for the declared time from when it was judged");
        assert_eq!(calls.arrive("ana", "pay", "k1", "h2", None, SILENT + 1).unwrap(), Arrival::KeyReused, "another input needs a new key");
        assert_eq!(calls.arrive("ana", "pay", "k2", "h1", None, SILENT + 1).unwrap(), Arrival::First, "a new key runs the action");
        assert_eq!(calls.sweep(SILENT + day).unwrap(), 1, "the sweep forgets it once the declared time has passed");
    }

    /// A key that is silent and never named its run is told the same,
    /// without a run.
    #[test]
    fn a_stopped_call_with_no_run_named_is_told_without_one() {
        let calls = AnsweredCalls::open(None, 24 * 60 * MINUTE).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 0).unwrap(), Arrival::First);
        let body = body_of(calls.arrive("ana", "pay", "k1", "h1", None, SILENT).unwrap());
        assert_eq!(body["error"], STOPPED_PART_WAY);
        assert!(body.get("run").is_none(), "{body}");
    }

    /// The server that stops a call because its caller left keeps the
    /// answer at once: the retry is told without waiting.
    #[test]
    fn a_call_stopped_when_its_caller_left_is_told_to_the_retry_at_once() {
        let calls = AnsweredCalls::open(None, 24 * 60 * MINUTE).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", Some("run-1"), 0).unwrap(), Arrival::First);
        calls.stopped(&ana(), Some("run-1"), 5).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 6).unwrap(), Arrival::Answered(stopped_part_way(Some("run-1"))));
        // A call that answered is not stopped after the fact.
        assert_eq!(calls.arrive("bo", "pay", "k1", "h1", None, 0).unwrap(), Arrival::First);
        let bo = KeptCall { actor: "bo".into(), ..ana() };
        calls.answer("bo", "pay", "k1", &answer("\"paid\""), 0).unwrap();
        calls.stopped(&bo, None, 7).unwrap();
        assert_eq!(calls.arrive("bo", "pay", "k1", "h1", None, 8).unwrap(), Arrival::Answered(answer("\"paid\"")));
    }

    /// A call judged stopped because it went silent, on a machine that
    /// slept or a store busy for three sayings, may answer after all: its
    /// answer replaces the kept stopping, so a later retry learns what it
    /// did. Only a kept stopping is replaced this way, never an answer.
    #[test]
    fn a_call_that_answers_after_it_was_judged_stopped_replaces_only_that_answer() {
        let calls = AnsweredCalls::open(None, 24 * 60 * MINUTE).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 0).unwrap(), Arrival::First);
        assert!(matches!(calls.arrive("ana", "pay", "k1", "h1", None, SILENT).unwrap(), Arrival::Answered(_)));
        calls.answer("ana", "pay", "k1", &answer("\"paid\""), SILENT).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, SILENT + 1).unwrap(), Arrival::Answered(answer("\"paid\"")), "the real answer replaces the stopping");
        calls.answer("ana", "pay", "k1", &answer("\"twice\""), SILENT + 1).unwrap();
        calls.stopped(&ana(), None, SILENT + 2).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, SILENT + 3).unwrap(), Arrival::Answered(answer("\"paid\"")), "a kept answer is never replaced");
    }

    /// A call that still runs keeps its key however long it runs, through
    /// a retry and through a sweep, and longer than the declared time.
    #[test]
    fn a_call_that_still_runs_keeps_its_key_however_long_it_runs() {
        let calls = AnsweredCalls::open(None, 2 * MINUTE).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 0).unwrap(), Arrival::First);
        for at in (1..=30).map(|n| n * MINUTE) {
            calls.still_running(&ana(), at).unwrap();
        }
        let later = 30 * MINUTE + SILENT - 1;
        assert_eq!(calls.sweep(later).unwrap(), 0, "a sweep keeps a call that still runs");
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, later).unwrap(), Arrival::StillRunning, "a retry is told it still runs");
        // Once nothing says it runs for the whole wait, it stopped part way.
        assert!(matches!(calls.arrive("ana", "pay", "k1", "h1", None, later + 1).unwrap(), Arrival::Answered(_)));
        // An answered call is not taken back to running.
        calls.answer("ana", "pay", "k1", &answer("1"), later + 1).unwrap();
        calls.still_running(&ana(), later + MINUTE).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, later + MINUTE).unwrap(), Arrival::Answered(answer("1")));
    }

    /// A run made for tests says it still runs more often, and the silent
    /// wait shrinks with it.
    #[test]
    fn the_silent_wait_is_three_sayings() {
        let calls = AnsweredCalls::open(None, MINUTE).unwrap().saying_still_running_every(Some(std::time::Duration::from_millis(200)));
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 0).unwrap(), Arrival::First);
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 599).unwrap(), Arrival::StillRunning);
        assert!(matches!(calls.arrive("ana", "pay", "k1", "h1", None, 600).unwrap(), Arrival::Answered(_)));
    }

    /// A store made before calls said they still run gains the columns, and
    /// its calls count from when they arrived and name no run.
    #[test]
    fn a_store_made_before_calls_said_they_run_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "create table answered_calls (actor_id text not null, action text not null, key text not null, input_hash text not null, started_ms integer not null, status integer, headers text, body blob, primary key (actor_id, action, key));
                 insert into answered_calls values ('ana', 'move_card', 'k1', 'h1', 0, null, null, null);",
            )
            .unwrap();
        let calls = AnsweredCalls::open(Some(&path), 24 * 60 * 60 * 1000).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 1).unwrap(), Arrival::StillRunning);
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, SILENT).unwrap(), Arrival::Answered(stopped_part_way(None)));
    }

    /// A call still running is not swept when the declared time is shorter
    /// than the silent wait: a retry while it runs is told it still runs,
    /// and does not run it again. Once silent for the wait, past its
    /// declared time, it goes.
    #[test]
    fn a_sweep_leaves_a_call_still_running() {
        let minute = 60 * 1000;
        let calls = AnsweredCalls::open(None, minute).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "running", "h1", None, 0).unwrap(), Arrival::First);
        assert_eq!(calls.arrive("ana", "move_card", "done", "h1", None, 0).unwrap(), Arrival::First);
        calls.answer("ana", "move_card", "done", &answer("1"), 0).unwrap();
        assert_eq!(calls.sweep(2 * minute).unwrap(), 1, "only the answer past its minute goes");
        assert_eq!(calls.arrive("ana", "move_card", "running", "h1", None, 2 * minute).unwrap(), Arrival::StillRunning);
        assert_eq!(calls.sweep(SILENT - 1).unwrap(), 0, "heard from within the silent wait");
        assert_eq!(calls.sweep(SILENT).unwrap(), 0, "a call silent for the wait is judged stopped, not forgotten");
        assert_eq!(calls.arrive("ana", "move_card", "running", "h1", None, SILENT).unwrap(), Arrival::Answered(stopped_part_way(None)));
        assert_eq!(calls.sweep(SILENT + minute).unwrap(), 1, "its stopping goes once kept for the declared time");
    }

    /// A sweep that finds a call silent for the wait, arrived longer ago
    /// than the declared time, keeps that it stopped part way: a retry
    /// after the sweep is told so, and does not run the action again.
    #[test]
    fn a_sweep_keeps_that_a_silent_call_stopped() {
        let calls = AnsweredCalls::open(None, MINUTE).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", Some("run-1"), 0).unwrap(), Arrival::First);
        calls.still_running(&ana(), MINUTE).unwrap();
        let later = MINUTE + SILENT;
        assert_eq!(calls.sweep(later).unwrap(), 0, "nothing is forgotten");
        assert_eq!(
            calls.arrive("ana", "pay", "k1", "h1", None, later).unwrap(),
            Arrival::Answered(stopped_part_way(Some("run-1"))),
            "the retry is told the first call stopped part way"
        );
        assert_eq!(calls.sweep(later + MINUTE - 1).unwrap(), 0, "kept for the declared time from the sweep");
        assert_eq!(calls.sweep(later + MINUTE).unwrap(), 1);
    }

    /// A call's own answer is kept for the declared time from when it
    /// answered, as the reference promises: a call that takes longer than
    /// the declared time still answers its retry, and the key is free once
    /// that time has passed since the answer.
    #[test]
    fn an_answer_is_kept_for_the_declared_time_from_when_it_answered() {
        let calls = AnsweredCalls::open(None, MINUTE).unwrap();
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 0).unwrap(), Arrival::First);
        calls.still_running(&ana(), MINUTE).unwrap();
        calls.answer("ana", "pay", "k1", &answer("\"paid\""), 2 * MINUTE).unwrap();
        assert_eq!(calls.sweep(2 * MINUTE + 1000).unwrap(), 0, "the answer is in its time");
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 2 * MINUTE + 1000).unwrap(), Arrival::Answered(answer("\"paid\"")), "a retry a second after the answer gets it");
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 3 * MINUTE - 1).unwrap(), Arrival::Answered(answer("\"paid\"")));
        assert_eq!(calls.arrive("ana", "pay", "k1", "h1", None, 3 * MINUTE).unwrap(), Arrival::First, "a minute after the answer, the key is free");
    }

    /// A server down for longer than the declared time comes back with a
    /// call that was running when it went down. Its first sweep, as a
    /// server starting runs it, keeps that the call stopped part way, and
    /// a retry is told so; nothing runs twice under the key.
    #[test]
    fn an_outage_longer_than_the_declared_time_runs_nothing_twice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        let hour = 60 * MINUTE;
        {
            let before = AnsweredCalls::open(Some(&path), MINUTE).unwrap();
            assert_eq!(before.arrive("ana", "pay", "k1", "h1", Some("run-1"), 0).unwrap(), Arrival::First);
            before.still_running(&ana(), MINUTE).unwrap();
            // The server goes down here, with the call running.
        }
        let after = AnsweredCalls::open(Some(&path), MINUTE).unwrap();
        assert_eq!(after.sweep(hour).unwrap(), 0, "the call is judged, not forgotten");
        assert_eq!(
            after.arrive("ana", "pay", "k1", "h1", None, hour + 1).unwrap(),
            Arrival::Answered(stopped_part_way(Some("run-1"))),
            "the retry is told the first call stopped part way"
        );
        assert_eq!(after.arrive("ana", "pay", "k2", "h1", None, hour + 1).unwrap(), Arrival::First, "a new key runs the action");
    }

    /// One arrival, made at `asked`, as a test of calls arriving at once
    /// reads it: `First`, `StillRunning`, `WaitedOut` for a call told the
    /// store was busy after waiting its whole turn (a disk too slow for
    /// that many writers: the call is refused, and would be sent again),
    /// and anything else in words, which no such test allows.
    fn found(asked: std::time::Instant, arrival: Result<Arrival, StoreProblem>) -> String {
        match arrival {
            Ok(arrival @ (Arrival::First | Arrival::StillRunning)) => format!("{arrival:?}"),
            Err(StoreProblem::Busy) if crate::sqlite_writes::waited_its_turn(asked) => "WaitedOut".to_string(),
            other => format!("failed after {:?}: {other:?}", asked.elapsed()),
        }
    }

    /// Hold what calls arriving at once with one key `found`: none failed,
    /// at most one was the first, and when none was, one of them was told
    /// the store was busy. Returns how many waited their turn out.
    fn one_was_first(found: &[String], round: usize) -> usize {
        let count = |wanted: &str| found.iter().filter(|found| found.as_str() == wanted).count();
        let (firsts, still_running, waited_out) = (count("First"), count("StillRunning"), count("WaitedOut"));
        assert_eq!(firsts + still_running + waited_out, found.len(), "round {round}: {found:?}");
        assert!(firsts == 1 || (firsts == 0 && waited_out > 0), "round {round}: {firsts} callers ran the action: {found:?}");
        waited_out
    }

    /// What `callers` calls, each on a connection of its own, found when
    /// all arrived at once with the key `key_of` gives each.
    fn arrived_at_once(path: &std::path::Path, callers: usize, key_of: impl Fn(usize) -> String + Sync) -> Vec<String> {
        let barrier = std::sync::Barrier::new(callers);
        std::thread::scope(|scope| {
            let arriving: Vec<_> = (0..callers)
                .map(|caller| {
                    let (barrier, key_of) = (&barrier, &key_of);
                    scope.spawn(move || {
                        let opening = std::time::Instant::now();
                        let calls = match AnsweredCalls::open(Some(path), 60_000) {
                            Ok(calls) => calls,
                            Err(problem) => {
                                barrier.wait();
                                return found(opening, Err(problem));
                            }
                        };
                        barrier.wait();
                        let asked = std::time::Instant::now();
                        found(asked, calls.arrive("ana", "move_card", &key_of(caller), "h1", None, 0))
                    })
                })
                .collect();
            arriving.into_iter().map(|caller| caller.join().unwrap()).collect()
        })
    }

    #[test]
    fn calls_from_separate_connections_with_one_key_run_once() {
        // A built server answers each request in its own process, each
        // with its own connection to the store: a key arriving on several
        // at once must still be the first call exactly once.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        for (callers, rounds) in [(8, 12), (32, 3)] {
            for round in 0..rounds {
                one_was_first(&arrived_at_once(&path, callers, |_| format!("k{callers}-{round}")), round);
            }
        }
    }

    /// Retries that arrive at once at a silent key, each on a connection of
    /// its own: none runs the action, and each that is not told the store
    /// was busy is given the one kept answer, which exactly one wrote.
    #[test]
    fn retries_arriving_at_once_at_a_silent_key_are_all_told_it_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        let first = AnsweredCalls::open(Some(&path), 24 * 60 * MINUTE).unwrap();
        assert_eq!(first.arrive("ana", "pay", "k1", "h1", Some("run-1"), 0).unwrap(), Arrival::First);
        let callers = 8;
        let barrier = std::sync::Barrier::new(callers);
        let found: Vec<String> = std::thread::scope(|scope| {
            let arriving: Vec<_> = (0..callers)
                .map(|_| {
                    let (barrier, path) = (&barrier, &path);
                    scope.spawn(move || {
                        let calls = AnsweredCalls::open(Some(path), 24 * 60 * MINUTE).unwrap();
                        barrier.wait();
                        let asked = std::time::Instant::now();
                        match calls.arrive("ana", "pay", "k1", "h1", None, SILENT) {
                            Ok(Arrival::Answered(kept)) if kept == stopped_part_way(Some("run-1")) => "Stopped".to_string(),
                            Err(StoreProblem::Busy) if crate::sqlite_writes::waited_its_turn(asked) => "WaitedOut".to_string(),
                            other => format!("{other:?}"),
                        }
                    })
                })
                .collect();
            arriving.into_iter().map(|caller| caller.join().unwrap()).collect()
        });
        let unexpected: Vec<&String> = found.iter().filter(|found| !["Stopped", "WaitedOut"].contains(&found.as_str())).collect();
        assert_eq!(unexpected, Vec::<&String>::new(), "{found:?}");
        assert!(found.iter().any(|found| found == "Stopped"), "{found:?}");
    }

    #[test]
    fn calls_from_separate_connections_with_keys_of_their_own_all_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        for (callers, rounds) in [(8, 5), (32, 1)] {
            for round in 0..rounds {
                // Each is the first with its key, unless it waited its
                // whole turn behind the others and was told so.
                let found = arrived_at_once(&path, callers, |caller| format!("k{callers}-{round}-{caller}"));
                let unexpected: Vec<&String> = found.iter().filter(|found| !["First", "WaitedOut"].contains(&found.as_str())).collect();
                assert_eq!(unexpected, Vec::<&String>::new(), "round {round} of {callers} callers");
                assert!(found.iter().any(|found| found == "First"), "round {round} of {callers} callers: none ran");
            }
        }
    }

    #[test]
    fn no_header_that_carries_a_secret_is_kept() {
        for (place, credential_header) in ["Set-Cookie", "cookie", "Authorization", "proxy-authorization"].iter().enumerate() {
            assert!(!keeps_header(credential_header), "header number {place} would be kept");
        }
        for kept in ["content-type", "location", "corvid-run"] {
            assert!(keeps_header(kept), "{kept}");
        }
    }

    const ARRIVE_IN_A_PROCESS: &str = "CORVID_TEST_ARRIVE_IN_A_PROCESS";

    /// Run only by [`calls_from_separate_processes_with_one_key_run_once`],
    /// in a process of its own: arrive once at the store, key and moment
    /// it names, and say what was found.
    #[test]
    fn one_call_arrives_in_this_process() {
        let Ok(asked) = std::env::var(ARRIVE_IN_A_PROCESS) else { return };
        let mut asked = asked.lines();
        let (path, key, at_ms) = (asked.next().unwrap(), asked.next().unwrap(), asked.next().unwrap().parse::<u128>().unwrap());
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        std::thread::sleep(std::time::Duration::from_millis(at_ms.saturating_sub(now_ms) as u64));
        // A built server's runner opens the store and arrives in one go.
        let asked = std::time::Instant::now();
        let arrival = AnsweredCalls::open(Some(std::path::Path::new(path)), 60_000).and_then(|calls| calls.arrive("ana", "move_card", key, "h1", None, 0));
        println!("\narrived: {}", found(asked, arrival));
    }

    #[test]
    fn calls_from_separate_processes_with_one_key_run_once() {
        // What a built server does: every request is a process, and two
        // servers may share one data directory.
        const CALLERS: usize = 6;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        AnsweredCalls::open(Some(&path), 60_000).unwrap();
        let this_test_binary = std::env::current_exe().unwrap();
        for round in 0..4 {
            let at_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() + 400;
            let callers: Vec<_> = (0..CALLERS)
                .map(|_| {
                    std::process::Command::new(&this_test_binary)
                        .args(["--exact", "answered_calls::tests::one_call_arrives_in_this_process", "--nocapture", "--test-threads=1"])
                        .env(ARRIVE_IN_A_PROCESS, format!("{}\nk{round}\n{at_ms}", path.display()))
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .unwrap()
                })
                .collect();
            let found: Vec<String> = callers
                .into_iter()
                .map(|caller| {
                    let said = String::from_utf8_lossy(&caller.wait_with_output().unwrap().stdout).into_owned();
                    said.lines().find_map(|line| line.strip_prefix("arrived: ")).unwrap_or_else(|| panic!("a caller said nothing: {said}")).to_string()
                })
                .collect();
            one_was_first(&found, round);
        }
    }

    /// Another connection to the store at `path` that has begun writing
    /// and has not finished: the store is busy until it is dropped.
    fn writing(path: &std::path::Path) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch("begin immediate").unwrap();
        conn
    }

    /// The store at `path` as it is once its wait has passed: it does not
    /// wait at all.
    fn waited_out(path: &std::path::Path) -> AnsweredCalls {
        let calls = AnsweredCalls::open(Some(path), 60_000).unwrap();
        calls.conn.lock().unwrap().busy_timeout(std::time::Duration::ZERO).unwrap();
        calls
    }

    #[test]
    fn a_store_busy_past_the_wait_refuses_the_call_and_does_not_run_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        let calls = waited_out(&path);
        let admit = || calls.admit(Some("ana"), "move_card", b"k1", "application/json", b"{}", None, 0);
        let busy = writing(&path);
        let refused = admit().unwrap_err();
        assert_eq!(refused, RetryRefusal::StoreBusy);
        assert_eq!(refused.status(), 503);
        assert_eq!(refused.body()["error"], "store_busy");
        let detail = refused.body()["detail"].as_str().unwrap().to_string();
        assert!(detail.contains("was not run") && detail.contains("same `Idempotency-Key`"), "{detail}");
        assert!(!detail.contains("database is locked"), "{detail}");
        drop(busy);
        // Nothing was kept of the refused call: sent again, it is the first.
        assert!(matches!(admit(), Ok(Admitted::First(_))), "the refused call left its key held");
        assert_eq!(admit(), Err(RetryRefusal::StillRunning));
    }

    #[test]
    fn every_step_at_a_busy_store_says_busy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        let calls = waited_out(&path);
        let _busy = writing(&path);
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 0), Err(StoreProblem::Busy));
        assert_eq!(calls.sweep(0), Err(StoreProblem::Busy));
        assert!(StoreProblem::Busy.to_string().contains("busy"), "{}", StoreProblem::Busy);
        assert_eq!(RetryRefusal::from(StoreProblem::Failed("disk full".into())), RetryRefusal::StoreFailed("disk full".into()));
    }

    #[test]
    fn an_answer_is_kept_once_the_store_is_free_again() {
        thread_local! {
            static BUSY: std::cell::RefCell<Option<Connection>> = const { std::cell::RefCell::new(None) };
        }
        /// What the store does when its wait for the other writer has
        /// passed, here at once: the other writer finishes just after.
        fn the_wait_passes_and_the_writer_finishes(_waits: i32) -> bool {
            BUSY.with(|busy| busy.borrow_mut().take());
            false
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        let calls = AnsweredCalls::open(Some(&path), 60_000).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 0).unwrap(), Arrival::First);
        BUSY.with(|busy| *busy.borrow_mut() = Some(writing(&path)));
        calls.conn.lock().unwrap().busy_handler(Some(the_wait_passes_and_the_writer_finishes)).unwrap();
        calls.answer("ana", "move_card", "k1", &answer("\"moved\""), 0).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 1).unwrap(), Arrival::Answered(answer("\"moved\"")));
    }

    #[test]
    fn an_answer_the_store_never_frees_for_is_reported_as_busy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("answered_calls.sqlite");
        let calls = AnsweredCalls::open(Some(&path), 60_000).unwrap();
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 0).unwrap(), Arrival::First);
        calls.conn.lock().unwrap().busy_timeout(std::time::Duration::ZERO).unwrap();
        let busy = writing(&path);
        assert_eq!(calls.answer("ana", "move_card", "k1", &answer("\"moved\""), 0), Err(StoreProblem::Busy));
        drop(busy);
        assert_eq!(calls.arrive("ana", "move_card", "k1", "h1", None, 1).unwrap(), Arrival::StillRunning, "the key is still held by the call that ran");
    }
}
