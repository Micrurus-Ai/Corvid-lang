//! The one rule for a call whose request never answered, for every Corvid
//! server (`docs/proposals/a-request-that-never-answered-is-recorded.md`).
//!
//! A person's record of a call says `pending` only while something can
//! still end it: the person has yet to confirm it, a reviewer has yet to
//! decide it, a durable queue holds it, or a request in a server that is
//! still alive is running it. Any other pending record is a call whose
//! server stopped, or was killed, before it answered, and it is ended here
//! as `failed` with [`SERVER_STOPPED`](crate::activity::SERVER_STOPPED).
//!
//! A server knows which by a mark, never by a clock. Each start of a server
//! is a [`ServerStart`]: a process others can ask about
//! (`crate::live_process`), whose lock the operating system releases when
//! the process ends, however it ends. The activity store is opened for
//! that start (`ActivityStore::held_by`), so each record says which start
//! last worked on its call. Then:
//!
//! - when a server starts, [`end_calls_of_ended_starts`] ends the calls of
//!   every start whose lock is free, and leaves those of a start still
//!   alive, so several servers may share one data directory;
//! - when a server stops, [`end_calls_of`] ends the calls it is cutting
//!   off, before it exits, so an ordinary stop leaves nothing for the next
//!   start to tidy.
//!
//! `corvid serve` calls these. A server built with `corvid build
//! --target=server` holds its start's lock in its own parent process, by
//! this runtime's lock code written into it ([`STARTS_DIR`]), and has a
//! runner call the same two functions ([`END_ENDED_ENV`],
//! [`END_OWN_ENV`]); its route runners open their store through
//! [`for_runner`].

use std::path::Path;

use crate::activity::{ActivityStore, Execution};
use crate::errors::RuntimeError;
use crate::live_process::LiveProcess;

/// The setting a built server gives each route runner it starts: the ID of
/// the server's start, which the runner's records are held by.
pub const SERVER_START_ENV: &str = "CORVID_SERVER_START";

/// The setting a built server starts one runner with once it holds its
/// start's lock: the runner ends the calls of every ended start
/// ([`end_calls_of_ended_starts`]) and exits. The server's own lock is
/// held, so its own start is never one of them.
pub const END_ENDED_ENV: &str = "CORVID_SERVER_START_END_ENDED";

/// The setting a built server starts one runner with when it stops on
/// purpose, after its requests have stopped and before it lets go of its
/// lock: the runner ends the calls the start named in
/// [`SERVER_START_ENV`] is cutting off ([`end_calls_of_start`]) and exits.
/// A server that was killed starts none; the next start ends what it left.
pub const END_OWN_ENV: &str = "CORVID_SERVER_START_END_OWN";

/// The directory, inside a server's data directory, of one lock file per
/// start. A built server takes its own lock there, so the name is written
/// into it.
pub const STARTS_DIR: &str = "server-starts";

/// One start of a server: its ID, and, with a data directory, the lock that
/// says the process is alive for as long as this value lives.
pub struct ServerStart(LiveProcess);

impl ServerStart {
    /// Begin a start of a server that keeps its records in `data_dir`, or
    /// in memory when there is none. Keep the value for the life of the
    /// process: dropping it says the server has ended.
    pub fn begin(data_dir: Option<&Path>) -> Result<Self, String> {
        match data_dir {
            Some(dir) => LiveProcess::open(&dir.join(STARTS_DIR)),
            None => LiveProcess::alone(),
        }
        .map(Self)
    }

    /// The start's ID, which its records are held by.
    pub fn id(&self) -> &str {
        self.0.name()
    }
}

/// Whether the server start `id` that kept its records in `data_dir` is
/// still running: its lock is held.
pub fn is_live(data_dir: &Path, id: &str) -> bool {
    LiveProcess::is_alive(&data_dir.join(STARTS_DIR), id)
}

/// A server starts: end every call whose request never answered because
/// the server running it has ended, and answer how many. A call held by a
/// start that is still alive is another server's and is left alone. A call
/// with no holder was recorded before starts were, by a server that has
/// since ended, and is ended too. With no data directory nothing outlives
/// a server, so every call the store holds is this start's own.
pub fn end_calls_of_ended_starts(store: &ActivityStore, data_dir: Option<&Path>, at_ms: u64) -> Result<usize, RuntimeError> {
    let Some(data_dir) = data_dir else { return Ok(0) };
    let mut ended = 0;
    for holder in store.unanswered_holders()? {
        if holder.as_deref().is_some_and(|id| is_live(data_dir, id)) {
            continue;
        }
        ended += store.end_unanswered_held_by(holder.as_deref(), &Execution::server_stopped(at_ms))?;
    }
    LiveProcess::forget_ended(&data_dir.join(STARTS_DIR));
    Ok(ended)
}

/// A server stops: end every call `start` holds whose request has not
/// answered, and answer how many. Called once the server has stopped
/// running its requests and before it exits.
pub fn end_calls_of(store: &ActivityStore, start: &ServerStart, at_ms: u64) -> Result<usize, RuntimeError> {
    end_calls_of_start(store, start.id(), at_ms)
}

/// [`end_calls_of`], for the start called `id`, which another process
/// holds: a built server's parent, whose runner ends its calls.
pub fn end_calls_of_start(store: &ActivityStore, id: &str, at_ms: u64) -> Result<usize, RuntimeError> {
    store.end_unanswered_held_by(Some(id), &Execution::server_stopped(at_ms))
}

/// What a server says at its start when it recorded `ended` calls of
/// servers that have ended as stopped; nothing when there were none.
pub fn said_at_start(ended: usize) -> Option<String> {
    let calls = match ended {
        0 => return None,
        1 => "1 call".to_string(),
        many => format!("{many} calls"),
    };
    Some(format!("recorded {calls} as stopped: left unanswered by a server that has ended"))
}

/// What a server says at its stop when it recorded `ended` calls it cut
/// off as stopped; nothing when there were none.
pub fn said_at_stop(ended: usize) -> Option<String> {
    let calls = match ended {
        0 => return None,
        1 => "1 call".to_string(),
        many => format!("{many} calls"),
    };
    Some(format!("recorded {calls} as stopped: not answered when this server stopped"))
}

/// `store`, writing for the server start a built server named to this
/// route runner in [`SERVER_START_ENV`]; unchanged when it named none.
pub fn for_runner(store: ActivityStore) -> ActivityStore {
    match std::env::var(SERVER_START_ENV) {
        Ok(start) if !start.trim().is_empty() => store.held_by(start.trim()),
        _ => store,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{ActivityRequest, Approval, Confirmation, RequestedBy, CALLER_LEFT_UNANSWERED, SERVER_STOPPED};

    fn request() -> ActivityRequest {
        ActivityRequest {
            tenant_id: "public".into(),
            actor_id: "ana".into(),
            action: "ponder".into(),
            requested_by: RequestedBy::Person,
            inputs: serde_json::json!({}),
            requested_ms: 1,
        }
    }

    fn store_of(dir: &Path, start: &ServerStart) -> ActivityStore {
        ActivityStore::open(dir.join("activity.sqlite")).unwrap().held_by(start.id())
    }

    fn execution(store: &ActivityStore, id: &str) -> serde_json::Value {
        serde_json::to_value(store.get(id, "public", "ana").unwrap().unwrap().execution).unwrap()
    }

    fn stopped(at_ms: u64) -> serde_json::Value {
        serde_json::json!({"status": "failed", "at_ms": at_ms, "error": {"public": SERVER_STOPPED}})
    }

    /// The words a person, a page and an assistant read, byte for byte.
    #[test]
    fn the_records_keep_their_words() {
        assert_eq!(serde_json::to_value(Execution::server_stopped(9)).unwrap(), stopped(9));
        assert_eq!(SERVER_STOPPED, "the server stopped before this call answered");
        assert_eq!(
            serde_json::to_value(Execution::caller_left(9)).unwrap(),
            serde_json::json!({"status": "cancelled", "at_ms": 9, "reason": "the caller left before this call answered"})
        );
        assert_eq!(CALLER_LEFT_UNANSWERED, "the caller left before this call answered");
        assert_eq!(SERVER_START_ENV, "CORVID_SERVER_START");
        assert_eq!(said_at_start(0), None);
        assert_eq!(said_at_start(1).unwrap(), "recorded 1 call as stopped: left unanswered by a server that has ended");
        assert_eq!(said_at_stop(0), None);
        assert_eq!(said_at_stop(3).unwrap(), "recorded 3 calls as stopped: not answered when this server stopped");
    }

    #[test]
    fn a_call_of_an_ended_start_is_ended_and_a_live_starts_is_left() {
        let dir = tempfile::tempdir().unwrap();
        let gone = ServerStart::begin(Some(dir.path())).unwrap();
        let other = ServerStart::begin(Some(dir.path())).unwrap();
        let cut_off = store_of(dir.path(), &gone).record(&request()).unwrap();
        let running = store_of(dir.path(), &other).record(&request()).unwrap();
        assert!(is_live(dir.path(), gone.id()) && is_live(dir.path(), other.id()));
        let gone_id = gone.id().to_string();
        drop(gone);
        assert!(!is_live(dir.path(), &gone_id), "a start that ended holds no lock");

        let next = ServerStart::begin(Some(dir.path())).unwrap();
        let store = store_of(dir.path(), &next);
        assert_eq!(end_calls_of_ended_starts(&store, Some(dir.path()), 7).unwrap(), 1);
        assert_eq!(execution(&store, &cut_off), stopped(7));
        assert_eq!(execution(&store, &running), serde_json::json!({"status": "pending"}), "another live server is running it");
        assert_eq!(end_calls_of_ended_starts(&store, Some(dir.path()), 8).unwrap(), 0, "ended once");
        assert_eq!(execution(&store, &cut_off), stopped(7));
        // Only the live starts' lock files are left.
        assert_eq!(std::fs::read_dir(dir.path().join(STARTS_DIR)).unwrap().count(), 2);
    }

    #[test]
    fn a_call_waiting_on_a_person_a_reviewer_or_the_queue_stays_pending() {
        let dir = tempfile::tempdir().unwrap();
        let gone = ServerStart::begin(Some(dir.path())).unwrap();
        let before = store_of(dir.path(), &gone);
        let to_confirm = before.record(&request()).unwrap();
        before.set_confirmation(&to_confirm, &Confirmation { status: "pending".into(), by: None, at_ms: None, id: Some("c1".into()), expires_ms: Some(99) }).unwrap();
        let to_decide = before.record(&request()).unwrap();
        before.set_approval(&to_decide, &Approval { id: "ap1".into(), status: "pending".into(), reviewer: None, at_ms: None }).unwrap();
        let durable = before.record(&request()).unwrap();
        before.hand_to_queue(&durable).unwrap();
        // A write that moves a durable run's call on leaves it the queue's.
        before.set_approval(&durable, &Approval { id: "ap2".into(), status: "approved".into(), reviewer: Some("bo".into()), at_ms: Some(2) }).unwrap();
        drop((before, gone));

        let next = ServerStart::begin(Some(dir.path())).unwrap();
        let store = store_of(dir.path(), &next);
        assert_eq!(end_calls_of_ended_starts(&store, Some(dir.path()), 7).unwrap(), 0);
        for id in [&to_confirm, &to_decide, &durable] {
            assert_eq!(execution(&store, id), serde_json::json!({"status": "pending"}));
        }

        // Once the person confirms, the start that runs the call holds it:
        // if that start ends before the call answers, the call is ended.
        store.decide_confirmation(&to_confirm, "ana", "confirmed", 8).unwrap();
        assert_eq!(end_calls_of_ended_starts(&store, Some(dir.path()), 9).unwrap(), 0, "its server is alive");
        drop((store, next));
        let last = ServerStart::begin(Some(dir.path())).unwrap();
        let store = store_of(dir.path(), &last);
        assert_eq!(end_calls_of_ended_starts(&store, Some(dir.path()), 10).unwrap(), 1);
        assert_eq!(execution(&store, &to_confirm), stopped(10));
        assert_eq!(execution(&store, &to_decide), serde_json::json!({"status": "pending"}));
    }

    /// A record an earlier release wrote names no start. Pending with
    /// nobody to move it on, it is ended: no live server of this release
    /// holds a record without its mark.
    #[test]
    fn a_pending_call_recorded_before_starts_were_is_ended() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("activity.sqlite");
        {
            // The table as releases before this one made it.
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "create table action_activity (
                    seq integer primary key autoincrement, tenant_id text not null, actor_id text not null, action text not null,
                    requested_by text not null, inputs text not null, requested_ms integer not null, confirmation text, approval text,
                    execution text not null, undo text, changes text, cost text, assistant_said text);
                 insert into action_activity (tenant_id, actor_id, action, requested_by, inputs, requested_ms, execution)
                    values ('public', 'ana', 'ponder', '{\"kind\":\"person\"}', '{}', 1, '{\"status\":\"pending\"}');
                 insert into action_activity (tenant_id, actor_id, action, requested_by, inputs, requested_ms, execution)
                    values ('public', 'ana', 'ponder', '{\"kind\":\"person\"}', '{}', 1, '{\"status\":\"succeeded\",\"at_ms\":2,\"result\":4}');
                 insert into action_activity (tenant_id, actor_id, action, requested_by, inputs, requested_ms, approval, execution)
                    values ('public', 'ana', 'ponder', '{\"kind\":\"person\"}', '{}', 1, '{\"id\":\"ap1\",\"status\":\"pending\"}', '{\"status\":\"pending\"}');",
            )
            .unwrap();
        }
        let start = ServerStart::begin(Some(dir.path())).unwrap();
        let store = store_of(dir.path(), &start);
        assert_eq!(end_calls_of_ended_starts(&store, Some(dir.path()), 7).unwrap(), 1);
        assert_eq!(execution(&store, "a1"), stopped(7));
        assert_eq!(execution(&store, "a2"), serde_json::json!({"status": "succeeded", "at_ms": 2, "result": 4}), "an ended record reads as it was written");
        assert_eq!(execution(&store, "a3"), serde_json::json!({"status": "pending"}), "a reviewer has still to decide it");
    }

    #[test]
    fn a_stopping_server_ends_its_own_calls_and_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let (stopping, other) = (ServerStart::begin(Some(dir.path())).unwrap(), ServerStart::begin(Some(dir.path())).unwrap());
        let store = store_of(dir.path(), &stopping);
        let cut_off = store.record(&request()).unwrap();
        let answered = store.record(&request()).unwrap();
        store.set_execution(&answered, &Execution::answered(serde_json::json!(4), false, 3)).unwrap();
        let elsewhere = store_of(dir.path(), &other).record(&request()).unwrap();
        assert_eq!(end_calls_of(&store, &stopping, 7).unwrap(), 1);
        assert_eq!(execution(&store, &cut_off), stopped(7));
        assert_eq!(execution(&store, &answered)["status"], "succeeded");
        assert_eq!(execution(&store, &elsewhere), serde_json::json!({"status": "pending"}));
        // A caller's leaving, noticed after the stop, does not write over it,
        // and a run that did end writes what it did.
        assert!(!store.end_if_pending(&cut_off, &Execution::caller_left(8)).unwrap());
        assert_eq!(execution(&store, &cut_off), stopped(7));
        store.set_execution(&cut_off, &Execution::answered(serde_json::json!(4), false, 9)).unwrap();
        assert_eq!(execution(&store, &cut_off)["status"], "succeeded");
    }

    /// A server that keeps nothing has an ID and no lock, and nothing to
    /// end at its start; at its stop it ends what it holds.
    #[test]
    fn a_server_with_no_data_directory_ends_its_calls_at_its_stop() {
        let start = ServerStart::begin(None).unwrap();
        let store = ActivityStore::in_memory().unwrap().held_by(start.id());
        let id = store.record(&request()).unwrap();
        assert_eq!(end_calls_of_ended_starts(&store, None, 5).unwrap(), 0);
        assert_eq!(end_calls_of(&store, &start, 7).unwrap(), 1);
        assert_eq!(execution(&store, &id), stopped(7));
    }

    #[test]
    fn a_holder_that_is_no_start_names_no_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_live(dir.path(), "../activity"));
        assert!(!is_live(dir.path(), ""));
        assert!(!is_live(dir.path(), "s-never-started"));
    }
}
