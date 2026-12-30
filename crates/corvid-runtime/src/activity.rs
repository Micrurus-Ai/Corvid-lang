//! The activity store (agent activity AA-1): one durable record per action
//! call, which the person it was made for can reload.
//!
//! A record keeps four parts apart, each updated on its own as the call
//! moves on: who asked and what ([`ActivityRequest`]), the person's
//! confirmation, a reviewer's approval, and what happened when it ran. So a
//! confirmed call that then failed reads as exactly that, never as one
//! status. The store is SQLite in the server's data directory, so the
//! history survives a restart and does not depend on traces.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::errors::RuntimeError;

/// Who asked for an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RequestedBy {
    /// The person, from a page or a live action.
    Person,
    /// An assistant: under a grant the person made, named by its ID and
    /// label, or in the person's own session.
    Assistant {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        delegation: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
}

/// A new call, as it is first recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityRequest {
    pub tenant_id: String,
    /// The person the call is made for, whose authority it runs under.
    pub actor_id: String,
    pub action: String,
    pub requested_by: RequestedBy,
    /// The action's inputs, as the call carried them.
    pub inputs: serde_json::Value,
    pub requested_ms: u64,
}

/// The person's decision on an assistant's request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmation {
    /// `pending`, `confirmed`, `declined`, `expired` or `revoked`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
    /// While `pending`: the waiting request's ID, which the person's
    /// `/__confirmations/<id>/confirm` and `/decline` name, so the page
    /// showing their history can decide it. Gone once decided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// While `pending`: when the request expires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_ms: Option<u64>,
}

/// A reviewer's decision, when the action needs approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approval {
    /// The approval queue's ID for it.
    pub id: String,
    /// `pending`, `approved`, `denied`, `expired` or `not_needed`: the
    /// call ran without reaching its `approve`, so nothing was approved.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
}

/// What happened when the action ran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Execution {
    /// Waiting on a confirmation or an approval, or still running: a call
    /// that answers a stream is pending until its stream ends.
    Pending,
    /// `items_sent` is there only for a call that answered a stream: how
    /// many items it sent. Such a call has no single answer, so its
    /// `result` is `null`.
    Succeeded {
        at_ms: u64,
        result: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        items_sent: Option<u64>,
    },
    /// The action answered with one of the error cases it declares, which
    /// the program chose to return (`return Err(NotFound(...))`): an
    /// answer, never a failure of the program. `error` is that case alone,
    /// as its JSON form, in the shape the reply carries it. Both servers
    /// write it through [`Execution::answered`].
    Returned { at_ms: u64, error: serde_json::Value },
    /// The run did not answer: a fault, a limit, a stop (its server's
    /// included), or a stream that failed. `error` is `{"public": ...}`, the
    /// sentence the caller was given. A stream that failed says how many
    /// items it sent first. A record written before `returned` existed may
    /// hold a declared error here; it is read as it was written.
    Failed {
        at_ms: u64,
        error: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        items_sent: Option<u64>,
    },
    /// A check stopped it before it ran.
    Refused { at_ms: u64, reason: String },
    /// It was stopped before it ended, by no failure of its own: the caller
    /// of a stream or of a plain call went away, or the person who started a
    /// run cancelled it.
    /// `reason` says which, and `items_sent`, for a stream, how many items
    /// were sent before.
    Cancelled {
        at_ms: u64,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        items_sent: Option<u64>,
    },
}

/// How the stream an action answered with ended, which is when its call's
/// record ends. Both servers say it in these words: `corvid serve` when its
/// event stream ends, a built server in its runner's end of a stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEnded {
    /// Every item was sent, then the `completed` event.
    Completed,
    /// The stream stopped with its `failed` event; `detail` is the sentence
    /// that event carried.
    Failed { detail: String },
    /// The caller went away before the stream ended.
    CallerLeft,
}

/// Why a stream whose caller went away was stopped, on its call's record.
pub const CALLER_LEFT: &str = "the caller left before the stream ended";

/// Why a run that the person who started it cancelled ended, on its call's
/// record.
pub const PERSON_STOPPED: &str = "the person who started the run stopped it";

/// Why a plain call whose caller went away was stopped, on its record: the
/// words of [`CALLER_LEFT`], for a call that answers once.
pub const CALLER_LEFT_UNANSWERED: &str = "the caller left before this call answered";

/// What the record of a call says when its server stopped, or was killed,
/// before the call answered (`crate::unanswered_calls`).
pub const SERVER_STOPPED: &str = "the server stopped before this call answered";

/// Who holds a durable run's record: the queue, which runs it again after a
/// restart, and never the server start that admitted it.
pub const HELD_BY_QUEUE: &str = "queue";

impl StreamEnded {
    /// Whether a stream that ended so was stopped by the person who started
    /// its run: they asked (`cancel_requested`), and it did not complete
    /// first. The one rule both servers record and log by.
    pub fn stopped_by_person(&self, cancel_requested: bool) -> bool {
        cancel_requested && *self != StreamEnded::Completed
    }

    /// The state a run of an action that answered this stream ends in: the
    /// same end its record has ([`Execution::streamed`]), in a run's words.
    /// Both servers end a streamed run through this.
    pub fn run_state(&self) -> crate::run_progress::RunState {
        use crate::run_progress::RunState;
        match self {
            StreamEnded::Completed => RunState::Succeeded,
            StreamEnded::Failed { .. } => RunState::Failed,
            StreamEnded::CallerLeft => RunState::Cancelled,
        }
    }
}

impl Execution {
    /// The record of a call that answered a stream, once that stream has
    /// ended `ended` after sending `items_sent` items: succeeded with the
    /// count, failed with the stream's own failure, or cancelled because
    /// its caller left.
    pub fn streamed(ended: &StreamEnded, items_sent: u64, at_ms: u64) -> Self {
        let items_sent = Some(items_sent);
        match ended {
            StreamEnded::Completed => Execution::Succeeded { at_ms, result: serde_json::Value::Null, items_sent },
            StreamEnded::Failed { detail } => Execution::Failed { at_ms, error: serde_json::json!({ "public": detail }), items_sent },
            StreamEnded::CallerLeft => Execution::Cancelled { at_ms, reason: CALLER_LEFT.into(), items_sent },
        }
    }

    /// What a run that answered did: `reply` is the action's answer in its
    /// public JSON form. An answer that is the action's declared error is
    /// `returned`, apart from a failure, kept as that error alone, in the
    /// shape the reply carries it. `corvid serve` and a built server both
    /// end a call that answered through this.
    pub fn answered(reply: serde_json::Value, declared_error: bool, at_ms: u64) -> Self {
        if declared_error {
            Execution::Returned { at_ms, error: reply.get("err").cloned().unwrap_or(reply) }
        } else {
            Execution::Succeeded { at_ms, result: reply, items_sent: None }
        }
    }

    /// A run that the person who started it cancelled before it ended
    /// (cancel a run CR-1): not a failure, and what it did before is kept.
    pub fn stopped_by_person(at_ms: u64) -> Self {
        Execution::Cancelled { at_ms, reason: PERSON_STOPPED.into(), items_sent: None }
    }

    /// The record of a call whose stream ended `ended` after `items_sent`
    /// items, its person having asked to cancel its run or not: cancelled
    /// by them when they stopped it ([`StreamEnded::stopped_by_person`]),
    /// and otherwise as the stream ended. Both servers record it so.
    pub fn stream_ended(ended: &StreamEnded, items_sent: u64, cancel_requested: bool, at_ms: u64) -> Self {
        if ended.stopped_by_person(cancel_requested) {
            Execution::stream_stopped_by_person(items_sent, at_ms)
        } else {
            Execution::streamed(ended, items_sent, at_ms)
        }
    }

    /// A run whose stream the person who started it cancelled after
    /// `items_sent` items: cancelled, with the count, never the failure the
    /// stop surfaced as in the stream.
    pub fn stream_stopped_by_person(items_sent: u64, at_ms: u64) -> Self {
        Execution::Cancelled { at_ms, reason: PERSON_STOPPED.into(), items_sent: Some(items_sent) }
    }

    /// A plain call stopped because its caller went away before it answered:
    /// cancelled, as a stream whose caller left is, by no failure of its own.
    pub fn caller_left(at_ms: u64) -> Self {
        Execution::Cancelled { at_ms, reason: CALLER_LEFT_UNANSWERED.into(), items_sent: None }
    }

    /// A call whose server stopped, or was killed, before it answered: it
    /// did not answer, so it failed, and says why.
    pub fn server_stopped(at_ms: u64) -> Self {
        Execution::failed_to_answer(SERVER_STOPPED, at_ms)
    }

    /// A run that did not answer: `detail` is the sentence the caller was
    /// given for it, never the failure's own words.
    pub fn failed_to_answer(detail: &str, at_ms: u64) -> Self {
        Execution::Failed { at_ms, error: serde_json::json!({ "public": detail }), items_sent: None }
    }
}

/// What a call's runs spent on models, from the run's own usage records
/// (`LlmUsageLedger::totals`): the known spend in dollars, exactly, and how
/// many calls cost an amount nobody knows, which the known spend leaves
/// out and never counts as $0. Written into the entry as `cost_usd` and,
/// when any, `unknown_cost_calls`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunCost {
    #[serde(with = "corvid_decimal::json_number::spend")]
    pub cost_usd: corvid_decimal::Decimal,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unknown_cost_calls: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

impl RunCost {
    /// What a run spent, as its usage ledger adds it up.
    pub fn of(totals: &crate::usage::LlmUsageTotals) -> Self {
        RunCost { cost_usd: totals.cost_usd, unknown_cost_calls: totals.unknown_cost_calls }
    }

    /// This and a later run of the same call, together. A sum past an
    /// exact amount keeps what was known and counts the later run's spend
    /// as unknown, so the total is never wrong, only incomplete.
    fn plus(&self, later: &RunCost) -> RunCost {
        match self.cost_usd.checked_add(&later.cost_usd) {
            Ok(cost_usd) => RunCost { cost_usd, unknown_cost_calls: self.unknown_cost_calls + later.unknown_cost_calls },
            Err(_) => RunCost { cost_usd: self.cost_usd, unknown_cost_calls: self.unknown_cost_calls + later.unknown_cost_calls + 1 },
        }
    }
}

/// One call's whole record, as the person reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActivityEntry {
    pub id: String,
    pub action: String,
    pub requested_by: RequestedBy,
    pub on_behalf_of: String,
    pub inputs: serde_json::Value,
    pub requested_ms: u64,
    /// What the assistant that asked said about it, in its own words
    /// (`assistant_answers::assistant_said`); absent when it said nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assistant_said: Option<String>,
    pub confirmation: Option<Confirmation>,
    pub approval: Option<Approval>,
    pub execution: Execution,
    /// What its runs spent on models, once one has ended; absent before.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub cost: Option<RunCost>,
    /// Filled by agent activity AA-2, when the change can be undone.
    pub undo: Option<serde_json::Value>,
    #[serde(skip)]
    pub tenant_id: String,
}

/// An assistant's request waiting for its person's confirmation (agent
/// activity AA-1b), kept in the store so a restart does not lose it.
#[derive(Debug, Clone, PartialEq)]
pub struct WaitingConfirmation {
    /// The confirmation's token, which the person's confirm and decline
    /// routes name.
    pub id: String,
    pub action: String,
    pub tenant_id: String,
    pub actor_id: String,
    /// The action's inputs as its own input decoder reads them.
    pub inputs: serde_json::Value,
    pub expires_ms: u64,
    /// The call's activity entry.
    pub activity: Option<String>,
    /// The grant the assistant asked under, rechecked when the person
    /// decides.
    pub delegation: Option<String>,
}

/// The most entries one list answers.
pub const MOST_LISTED: usize = 200;

pub struct ActivityStore {
    conn: Mutex<Connection>,
    /// The server start this store writes for (`crate::unanswered_calls`):
    /// each write that moves a call on says this start holds it.
    holder: Option<String>,
}

/// A record whose call nothing is waiting to move on: its execution is
/// pending, the person has not still to confirm it, a reviewer has not still
/// to decide it, and no durable queue holds it. Such a call is running in a
/// request, or its request never answered; which, its `held_by` says.
fn unanswered() -> String {
    format!(
        "json_extract(execution, '$.status') = 'pending'
         and coalesce(json_extract(confirmation, '$.status'), '') <> 'pending'
         and coalesce(json_extract(approval, '$.status'), '') <> 'pending'
         and coalesce(held_by, '') <> '{HELD_BY_QUEUE}'"
    )
}

/// The columns a waiting request is read from, in [`waiting_row`]'s order.
const WAITING_COLUMNS: &str = "id, action, tenant_id, actor_id, inputs, expires_ms, activity, delegation";

/// A waiting request read from a row of [`WAITING_COLUMNS`].
fn waiting_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WaitingConfirmation> {
    let inputs: String = row.get(4)?;
    Ok(WaitingConfirmation {
        id: row.get(0)?,
        action: row.get(1)?,
        tenant_id: row.get(2)?,
        actor_id: row.get(3)?,
        inputs: serde_json::from_str(&inputs).unwrap_or(serde_json::Value::Null),
        expires_ms: row.get::<_, i64>(5)? as u64,
        activity: row.get(6)?,
        delegation: row.get(7)?,
    })
}

impl ActivityStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RuntimeError> {
        let conn = Connection::open(path.as_ref()).map_err(store_error)?;
        Self::with(conn)
    }

    pub fn in_memory() -> Result<Self, RuntimeError> {
        Self::with(Connection::open_in_memory().map_err(store_error)?)
    }

    fn with(conn: Connection) -> Result<Self, RuntimeError> {
        crate::sqlite_schema::prepare(&conn, |conn| {
            conn.execute_batch(
                "create table if not exists action_activity (
                    seq integer primary key autoincrement,
                    tenant_id text not null,
                    actor_id text not null,
                    action text not null,
                    requested_by text not null,
                    inputs text not null,
                    requested_ms integer not null,
                    confirmation text,
                    approval text,
                    execution text not null,
                    undo text
                 );
                 create index if not exists action_activity_person on action_activity (tenant_id, actor_id, seq);",
            )?;
            conn.execute_batch(
                "create table if not exists waiting_confirmation (
                    id text primary key,
                    action text not null,
                    tenant_id text not null,
                    actor_id text not null,
                    inputs text not null,
                    expires_ms integer not null,
                    activity text,
                    delegation text
                 );
                 create index if not exists waiting_confirmation_delegation on waiting_confirmation (delegation);",
            )?;
            // The rows a reversible change wrote (AA-2), kept apart from
            // what a person reads, what a call's runs cost, what its
            // assistant said, and which server start holds the call: a
            // store made before any of them gains the column here.
            for column in ["changes", "cost", "assistant_said", "held_by"] {
                crate::sqlite_schema::add_column_if_missing(conn, "action_activity", column, "text")?;
            }
            Ok(())
        })
        .map_err(store_error)?;
        Ok(Self { conn: Mutex::new(conn), holder: None })
    }

    /// This store, writing for the server start `start`
    /// (`crate::unanswered_calls::ServerStart`): every write that moves a
    /// call on (a new record, its confirmation, its approval, its
    /// execution) says that start holds the call, so a later start can tell
    /// a call still running from one whose server is gone.
    pub fn held_by(mut self, start: &str) -> Self {
        self.holder = Some(start.to_string());
        self
    }

    /// Hand entry `id` to the durable queue: its call is a durable run,
    /// which a worker runs again after a restart, so no server start's end
    /// ends its record.
    pub fn hand_to_queue(&self, id: &str) -> Result<(), RuntimeError> {
        let Some(seq) = seq_of(id) else { return Ok(()) };
        let conn = self.lock()?;
        conn.execute("update action_activity set held_by = ?1 where seq = ?2", params![HELD_BY_QUEUE, seq]).map_err(store_error)?;
        Ok(())
    }

    /// The holders of the calls whose requests have not answered: each
    /// server start that holds one, and `None` when a record written before
    /// starts were recorded is among them.
    pub fn unanswered_holders(&self) -> Result<Vec<Option<String>>, RuntimeError> {
        let conn = self.lock()?;
        let mut statement = conn.prepare(&format!("select distinct held_by from action_activity where {}", unanswered())).map_err(store_error)?;
        let rows = statement.query_map([], |row| row.get::<_, Option<String>>(0)).map_err(store_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(store_error)
    }

    /// Ends, with `execution`, every call `holder` holds whose request has
    /// not answered, and answers how many. A call waiting on its person, a
    /// reviewer or the durable queue is not one, and is left as it is.
    pub fn end_unanswered_held_by(&self, holder: Option<&str>, execution: &Execution) -> Result<usize, RuntimeError> {
        let conn = self.lock()?;
        conn.execute(
            &format!("update action_activity set execution = ?1 where {} and held_by is ?2", unanswered()),
            params![to_json(execution), holder],
        )
        .map_err(store_error)
    }

    /// Takes the connection lock. A panic while the lock was held poisons it;
    /// a poisoned lock is reported as an error rather than panicking the
    /// caller, because SQLite can leave the connection mid-statement or
    /// mid-transaction when a holder panics.
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, RuntimeError> {
        self.conn
            .lock()
            .map_err(|_| RuntimeError::Other("the activity store lock is poisoned by an earlier panic".into()))
    }

    /// Records a new call, with its execution pending, and answers its ID.
    pub fn record(&self, request: &ActivityRequest) -> Result<String, RuntimeError> {
        let conn = self.lock()?;
        conn.execute(
            "insert into action_activity (tenant_id, actor_id, action, requested_by, inputs, requested_ms, execution, held_by)
             values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                request.tenant_id,
                request.actor_id,
                request.action,
                to_json(&request.requested_by),
                request.inputs.to_string(),
                request.requested_ms as i64,
                to_json(&Execution::Pending),
                self.holder,
            ],
        )
        .map_err(store_error)?;
        Ok(format!("a{}", conn.last_insert_rowid()))
    }

    pub fn set_confirmation(&self, id: &str, confirmation: &Confirmation) -> Result<(), RuntimeError> {
        self.set(id, "confirmation", &to_json(confirmation))
    }

    /// Records on entry `id` that its waiting confirmation was decided:
    /// `status` (`confirmed`, `declined`, `expired` or `revoked`), by whom
    /// and when. A request that will not run is ended as refused, with
    /// the reason "the request was <status>".
    pub fn decide_confirmation(&self, id: &str, by: &str, status: &str, at_ms: u64) -> Result<(), RuntimeError> {
        self.set_confirmation(id, &Confirmation { status: status.into(), by: Some(by.into()), at_ms: Some(at_ms), id: None, expires_ms: None })?;
        if status != "confirmed" {
            self.set_execution(id, &Execution::Refused { at_ms, reason: format!("the request was {status}") })?;
        }
        Ok(())
    }

    pub fn set_approval(&self, id: &str, approval: &Approval) -> Result<(), RuntimeError> {
        self.set(id, "approval", &to_json(approval))
    }

    pub fn set_execution(&self, id: &str, execution: &Execution) -> Result<(), RuntimeError> {
        self.set(id, "execution", &to_json(execution))
    }

    /// Ends entry `id` with `execution` only while it has not ended: a
    /// server ends a call whose run was stopped from outside this way, and
    /// never writes over what the run itself recorded. Answers whether it
    /// ended the entry.
    pub fn end_if_pending(&self, id: &str, execution: &Execution) -> Result<bool, RuntimeError> {
        let Some(seq) = seq_of(id) else { return Ok(false) };
        let conn = self.lock()?;
        let ended = conn
            .execute(
                "update action_activity set execution = ?1 where seq = ?2 and execution = ?3",
                params![to_json(execution), seq, to_json(&Execution::Pending)],
            )
            .map_err(store_error)?;
        Ok(ended > 0)
    }

    /// Adds what one run of entry `id` spent to what its earlier runs
    /// spent: a call a durable job runs again is charged for every run.
    pub fn charge(&self, id: &str, cost: &RunCost) -> Result<(), RuntimeError> {
        let Some(seq) = seq_of(id) else {
            return Err(RuntimeError::Other(format!("no activity entry `{id}`")));
        };
        let mut conn = self.lock()?;
        let transaction = crate::sqlite_writes::begin(&mut conn).map_err(store_error)?;
        let earlier: Option<String> = transaction
            .query_row("select cost from action_activity where seq = ?1", params![seq], |row| row.get(0))
            .optional()
            .map_err(store_error)?
            .flatten();
        let total = match earlier.and_then(|text| serde_json::from_str::<RunCost>(&text).ok()) {
            Some(earlier) => earlier.plus(cost),
            None => cost.clone(),
        };
        transaction.execute("update action_activity set cost = ?1 where seq = ?2", params![to_json(&total), seq]).map_err(store_error)?;
        transaction.commit().map_err(store_error)
    }

    /// What the assistant that asked for entry `id` said about it, in its
    /// own words, already cleaned and capped
    /// (`assistant_answers::assistant_said`).
    pub fn set_assistant_said(&self, id: &str, said: &str) -> Result<(), RuntimeError> {
        self.set(id, "assistant_said", said)
    }

    /// The entry's undo part, as the person reads it (AA-2).
    pub fn set_undo(&self, id: &str, undo: &serde_json::Value) -> Result<(), RuntimeError> {
        self.set(id, "undo", &undo.to_string())
    }

    /// The rows a reversible change wrote, which undo restores (AA-2).
    pub fn set_changes(&self, id: &str, changes: &[crate::change_log::RowChange]) -> Result<(), RuntimeError> {
        self.set(id, "changes", &to_json(&changes))
    }

    /// A reversible action's run ended in success: keep the rows it
    /// changed on entry `id` and offer undo, unless it changed nothing or
    /// wrote something undo cannot restore. A change undo cannot restore
    /// says why on the entry, `{"available": false, "detail": ...}`, so the
    /// person reads it there. Both servers call this once the action
    /// answers.
    pub fn offer_undo(&self, id: &str, log: &crate::change_log::ChangeLog) -> Result<(), RuntimeError> {
        if let Some(reason) = log.unrestorable() {
            return self.set_undo(id, &serde_json::json!({ "available": false, "detail": reason }));
        }
        let changes = log.net_changes();
        if changes.is_empty() {
            return Ok(());
        }
        self.set_changes(id, &changes)?;
        self.set_undo(id, &serde_json::json!({ "available": true }))
    }

    pub fn changes(&self, id: &str) -> Result<Vec<crate::change_log::RowChange>, RuntimeError> {
        let Some(seq) = seq_of(id) else { return Ok(Vec::new()) };
        let conn = self.lock()?;
        let text: Option<String> = conn
            .query_row("select changes from action_activity where seq = ?1", params![seq], |row| row.get(0))
            .optional()
            .map_err(store_error)?
            .flatten();
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }

    /// Keep an assistant's request until its person decides.
    pub fn hold_confirmation(&self, waiting: &WaitingConfirmation) -> Result<(), RuntimeError> {
        let conn = self.lock()?;
        conn.execute(
            "insert into waiting_confirmation (id, action, tenant_id, actor_id, inputs, expires_ms, activity, delegation)
             values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                waiting.id,
                waiting.action,
                waiting.tenant_id,
                waiting.actor_id,
                waiting.inputs.to_string(),
                waiting.expires_ms as i64,
                waiting.activity,
                waiting.delegation,
            ],
        )
        .map_err(store_error)?;
        Ok(())
    }

    /// The waiting request `id`, still waiting.
    pub fn waiting_confirmation(&self, id: &str) -> Result<Option<WaitingConfirmation>, RuntimeError> {
        let conn = self.lock()?;
        conn.query_row(&format!("select {WAITING_COLUMNS} from waiting_confirmation where id = ?1"), params![id], waiting_row)
            .optional()
            .map_err(store_error)
    }

    /// End every request still waiting under `delegation`, because its
    /// person revoked it (assistant authority B11-4), and return them so
    /// each is recorded as revoked. Nothing made under a revoked grant is
    /// left pending.
    pub fn end_confirmations_under(&self, delegation: &str) -> Result<Vec<WaitingConfirmation>, RuntimeError> {
        let mut conn = self.lock()?;
        let transaction = crate::sqlite_writes::begin(&mut conn).map_err(store_error)?;
        let ended = {
            let mut select = transaction
                .prepare(&format!("select {WAITING_COLUMNS} from waiting_confirmation where delegation = ?1"))
                .map_err(store_error)?;
            let rows = select.query_map(params![delegation], waiting_row).map_err(store_error)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(store_error)?
        };
        transaction.execute("delete from waiting_confirmation where delegation = ?1", params![delegation]).map_err(store_error)?;
        transaction.commit().map_err(store_error)?;
        Ok(ended)
    }

    /// The request is decided: it waits no more. `true` when this call
    /// removed it, so of two deciders at once only one goes on.
    pub fn end_confirmation(&self, id: &str) -> Result<bool, RuntimeError> {
        let conn = self.lock()?;
        let removed = conn.execute("delete from waiting_confirmation where id = ?1", params![id]).map_err(store_error)?;
        Ok(removed > 0)
    }

    /// The entry for the approval queue's `approval_id`, so a reviewer's
    /// decision and the run it releases update the call they belong to.
    pub fn by_approval(&self, approval_id: &str) -> Result<Option<String>, RuntimeError> {
        let conn = self.lock()?;
        conn.query_row(
            "select seq from action_activity where json_extract(approval, '$.id') = ?1 order by seq desc limit 1",
            params![approval_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map(|seq| seq.map(|seq| format!("a{seq}")))
        .map_err(store_error)
    }

    /// Entry `id`, only when it belongs to `actor_id` in `tenant_id`.
    pub fn get(&self, id: &str, tenant_id: &str, actor_id: &str) -> Result<Option<ActivityEntry>, RuntimeError> {
        let Some(seq) = seq_of(id) else { return Ok(None) };
        let conn = self.lock()?;
        conn.query_row(
            &format!("{SELECT} where seq = ?1 and tenant_id = ?2 and actor_id = ?3"),
            params![seq, tenant_id, actor_id],
            read_entry,
        )
        .optional()
        .map_err(store_error)
    }

    /// The person's own entries, newest first: at most `limit` (capped at
    /// [`MOST_LISTED`]), before entry `before` when given.
    pub fn list(&self, tenant_id: &str, actor_id: &str, limit: usize, before: Option<&str>) -> Result<Vec<ActivityEntry>, RuntimeError> {
        let before = before.and_then(seq_of).unwrap_or(i64::MAX);
        let conn = self.lock()?;
        let mut statement = conn
            .prepare(&format!("{SELECT} where tenant_id = ?1 and actor_id = ?2 and seq < ?3 order by seq desc limit ?4"))
            .map_err(store_error)?;
        let rows = statement
            .query_map(params![tenant_id, actor_id, before, limit.clamp(1, MOST_LISTED) as i64], read_entry)
            .map_err(store_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(store_error)
    }

    fn set(&self, id: &str, column: &str, value: &str) -> Result<(), RuntimeError> {
        let Some(seq) = seq_of(id) else {
            return Err(RuntimeError::Other(format!("no activity entry `{id}`")));
        };
        let conn = self.lock()?;
        // A write that moves the call on says which server start holds it
        // now; a durable run's record stays the queue's.
        let moves_the_call_on = matches!(column, "confirmation" | "approval" | "execution");
        match self.holder.as_deref().filter(|_| moves_the_call_on) {
            Some(holder) => conn.execute(
                &format!("update action_activity set {column} = ?1, held_by = case when held_by is ?4 then held_by else ?3 end where seq = ?2"),
                params![value, seq, holder, HELD_BY_QUEUE],
            ),
            None => conn.execute(&format!("update action_activity set {column} = ?1 where seq = ?2"), params![value, seq]),
        }
        .map_err(store_error)?;
        Ok(())
    }
}

const SELECT: &str =
    "select seq, tenant_id, actor_id, action, requested_by, inputs, requested_ms, confirmation, approval, execution, undo, cost, assistant_said from action_activity";

fn read_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<ActivityEntry> {
    let json = |index: usize| -> rusqlite::Result<Option<serde_json::Value>> {
        Ok(row.get::<_, Option<String>>(index)?.and_then(|text| serde_json::from_str(&text).ok()))
    };
    Ok(ActivityEntry {
        id: format!("a{}", row.get::<_, i64>(0)?),
        tenant_id: row.get(1)?,
        on_behalf_of: row.get(2)?,
        action: row.get(3)?,
        requested_by: parsed(json(4)?).unwrap_or(RequestedBy::Person),
        inputs: json(5)?.unwrap_or(serde_json::Value::Null),
        requested_ms: row.get::<_, i64>(6)? as u64,
        confirmation: parsed(json(7)?),
        approval: parsed(json(8)?),
        execution: parsed(json(9)?).unwrap_or(Execution::Pending),
        undo: json(10)?,
        cost: parsed(json(11)?),
        assistant_said: row.get(12)?,
    })
}

/// A stored part, read back as its type.
fn parsed<T: serde::de::DeserializeOwned>(value: Option<serde_json::Value>) -> Option<T> {
    value.and_then(|value| serde_json::from_value(value).ok())
}

fn seq_of(id: &str) -> Option<i64> {
    id.strip_prefix('a')?.parse().ok()
}

fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("an activity part serializes")
}

fn store_error(error: rusqlite::Error) -> RuntimeError {
    RuntimeError::Other(format!("the activity store failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(actor: &str, by: RequestedBy) -> ActivityRequest {
        ActivityRequest {
            tenant_id: "public".into(),
            actor_id: actor.into(),
            action: "move_card".into(),
            requested_by: by,
            inputs: serde_json::json!({"card": 7}),
            requested_ms: 1,
        }
    }

    #[test]
    fn a_confirmed_call_that_failed_keeps_both_apart() {
        let store = ActivityStore::in_memory().unwrap();
        let id = store.record(&request("ana", RequestedBy::Assistant { delegation: Some("d1".into()), label: Some("Desk assistant".into()) })).unwrap();
        store.set_confirmation(&id, &Confirmation { status: "confirmed".into(), by: Some("ana".into()), at_ms: Some(2), id: None, expires_ms: None }).unwrap();
        let conflict = serde_json::json!({"tag": "variant", "type": "Conflict", "variant": "Changed", "fields": [{"id": 7, "revision": 4}]});
        store.set_execution(&id, &Execution::Failed { at_ms: 3, error: conflict.clone(), items_sent: None }).unwrap();

        let entry = store.get(&id, "public", "ana").unwrap().expect("ana's entry");
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["requested_by"], serde_json::json!({"kind": "assistant", "delegation": "d1", "label": "Desk assistant"}));
        assert_eq!(json["confirmation"]["status"], "confirmed");
        assert_eq!(json["approval"], serde_json::Value::Null);
        assert_eq!(json["execution"], serde_json::json!({"status": "failed", "at_ms": 3, "error": conflict}));
        assert!(json.get("tenant_id").is_none());
    }

    #[test]
    fn only_the_person_reads_their_entries_newest_first() {
        let store = ActivityStore::in_memory().unwrap();
        let first = store.record(&request("ana", RequestedBy::Person)).unwrap();
        let second = store.record(&request("ana", RequestedBy::Person)).unwrap();
        store.record(&request("bo", RequestedBy::Person)).unwrap();
        assert!(store.get(&first, "public", "bo").unwrap().is_none(), "another person's entry is not theirs");
        let ids: Vec<String> = store.list("public", "ana", 50, None).unwrap().into_iter().map(|entry| entry.id).collect();
        assert_eq!(ids, [second.clone(), first.clone()]);
        let older: Vec<String> = store.list("public", "ana", 50, Some(&second)).unwrap().into_iter().map(|entry| entry.id).collect();
        assert_eq!(older, [first]);
    }

    #[test]
    fn a_waiting_confirmation_survives_reopening_the_store_and_ends_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("activity.sqlite");
        let waiting = WaitingConfirmation {
            id: "c1".into(),
            action: "move_card".into(),
            tenant_id: "public".into(),
            actor_id: "ana".into(),
            inputs: serde_json::json!({"card": 7}),
            expires_ms: 99,
            activity: Some("a1".into()),
            delegation: Some("d1".into()),
        };
        ActivityStore::open(&path).unwrap().hold_confirmation(&waiting).unwrap();
        let reopened = ActivityStore::open(&path).unwrap();
        assert_eq!(reopened.waiting_confirmation("c1").unwrap(), Some(waiting));
        assert!(reopened.end_confirmation("c1").unwrap());
        assert!(!reopened.end_confirmation("c1").unwrap(), "a decision ends it once");
        assert_eq!(reopened.waiting_confirmation("c1").unwrap(), None);
    }

    /// B11-4: revoking a grant ends every request waiting under it, and no
    /// other.
    #[test]
    fn ending_a_grants_requests_leaves_the_others_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let store = ActivityStore::open(dir.path().join("activity.sqlite")).unwrap();
        let waiting = |id: &str, delegation: Option<&str>| WaitingConfirmation {
            id: id.into(),
            action: "move_card".into(),
            tenant_id: "public".into(),
            actor_id: "ana".into(),
            inputs: serde_json::json!({"card": 7}),
            expires_ms: 99,
            activity: None,
            delegation: delegation.map(Into::into),
        };
        for (id, delegation) in [("c1", Some("d1")), ("c2", Some("d1")), ("c3", Some("d2")), ("c4", None)] {
            store.hold_confirmation(&waiting(id, delegation)).unwrap();
        }
        let mut ended: Vec<String> = store.end_confirmations_under("d1").unwrap().into_iter().map(|w| w.id).collect();
        ended.sort();
        assert_eq!(ended, ["c1", "c2"]);
        assert_eq!(store.waiting_confirmation("c1").unwrap(), None);
        assert!(store.waiting_confirmation("c3").unwrap().is_some(), "another grant's request still waits");
        assert!(store.waiting_confirmation("c4").unwrap().is_some(), "the person's own request still waits");
        assert!(store.end_confirmations_under("d1").unwrap().is_empty(), "ended once");
    }

    #[test]
    fn the_history_survives_reopening_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("activity.sqlite");
        let id = {
            let store = ActivityStore::open(&path).unwrap();
            let id = store.record(&request("ana", RequestedBy::Person)).unwrap();
            store.set_execution(&id, &Execution::Succeeded { at_ms: 5, result: serde_json::json!({"id": 7}), items_sent: None }).unwrap();
            id
        };
        let reopened = ActivityStore::open(&path).unwrap();
        let entry = reopened.get(&id, "public", "ana").unwrap().expect("kept across a restart");
        assert_eq!(entry.execution, Execution::Succeeded { at_ms: 5, result: serde_json::json!({"id": 7}), items_sent: None });
    }

    /// The record of a streamed call, in the form both servers write it and
    /// a person reads it; a call that answered once carries no count.
    #[test]
    fn a_streamed_call_is_recorded_by_how_its_stream_ended() {
        let json = |execution: Execution| serde_json::to_value(execution).unwrap();
        assert_eq!(
            json(Execution::streamed(&StreamEnded::Completed, 3, 9)),
            serde_json::json!({"status": "succeeded", "at_ms": 9, "result": null, "items_sent": 3})
        );
        assert_eq!(
            json(Execution::streamed(&StreamEnded::Failed { detail: "The handler failed.".into() }, 1, 9)),
            serde_json::json!({"status": "failed", "at_ms": 9, "error": {"public": "The handler failed."}, "items_sent": 1})
        );
        assert_eq!(
            json(Execution::streamed(&StreamEnded::CallerLeft, 2, 9)),
            serde_json::json!({"status": "cancelled", "at_ms": 9, "reason": CALLER_LEFT, "items_sent": 2})
        );
        assert_eq!(
            json(Execution::stopped_by_person(9)),
            serde_json::json!({"status": "cancelled", "at_ms": 9, "reason": PERSON_STOPPED}),
            "a run that sent no stream carries no count"
        );
        assert_eq!(
            json(Execution::stream_stopped_by_person(2, 9)),
            serde_json::json!({"status": "cancelled", "at_ms": 9, "reason": PERSON_STOPPED, "items_sent": 2})
        );
        assert_eq!(json(Execution::answered(serde_json::json!(4), false, 9)), serde_json::json!({"status": "succeeded", "at_ms": 9, "result": 4}));
        // A record written before the count existed reads back as it was.
        let old: Execution = serde_json::from_value(serde_json::json!({"status": "succeeded", "at_ms": 9, "result": {"public": "a stream has no single JSON form"}})).unwrap();
        assert_eq!(old, Execution::Succeeded { at_ms: 9, result: serde_json::json!({"public": "a stream has no single JSON form"}), items_sent: None });
    }

    /// A declared error the action returned is recorded `returned`, apart
    /// from a run that did not answer, which stays `failed`; a success is
    /// unchanged. A record written before `returned` existed reads back as
    /// it was written, `failed`.
    #[test]
    fn a_returned_error_is_recorded_apart_from_a_failure() {
        let json = |execution: Execution| serde_json::to_value(execution).unwrap();
        let not_found = serde_json::json!({"tag": "variant", "type": "Lookup", "variant": "NotFound", "fields": [7]});
        assert_eq!(
            json(Execution::answered(serde_json::json!({"tag": "err", "err": not_found.clone()}), true, 9)),
            serde_json::json!({"status": "returned", "at_ms": 9, "error": not_found})
        );
        assert_eq!(
            json(Execution::failed_to_answer("The handler failed.", 9)),
            serde_json::json!({"status": "failed", "at_ms": 9, "error": {"public": "The handler failed."}})
        );
        assert_eq!(json(Execution::answered(serde_json::json!({"id": 7}), false, 9)), serde_json::json!({"status": "succeeded", "at_ms": 9, "result": {"id": 7}}));
        let old: Execution = serde_json::from_value(serde_json::json!({"status": "failed", "at_ms": 9, "error": not_found})).unwrap();
        assert_eq!(old, Execution::Failed { at_ms: 9, error: not_found, items_sent: None });
        // Kept across a restart in the store's own form.
        let store = ActivityStore::in_memory().unwrap();
        let id = store.record(&request("ana", RequestedBy::Person)).unwrap();
        store.set_execution(&id, &Execution::answered(serde_json::json!({"tag": "err", "err": "gone"}), true, 4)).unwrap();
        assert_eq!(store.get(&id, "public", "ana").unwrap().unwrap().execution, Execution::Returned { at_ms: 4, error: serde_json::json!("gone") });
        // A run's state says it in the same word as the person's record.
        let returned = json(Execution::answered(serde_json::json!("gone"), true, 4));
        assert_eq!(returned["status"], crate::run_progress::RunState::Returned.word());
    }

    /// A streamed run ends as its record does: succeeded, failed or
    /// cancelled, never succeeded for a stream that did not complete.
    #[test]
    fn a_streamed_run_ends_as_its_record_does() {
        use crate::run_progress::RunState;
        for (ended, state, status) in [
            (StreamEnded::Completed, RunState::Succeeded, "succeeded"),
            (StreamEnded::Failed { detail: "The handler failed.".into() }, RunState::Failed, "failed"),
            (StreamEnded::CallerLeft, RunState::Cancelled, "cancelled"),
        ] {
            assert_eq!(ended.run_state(), state);
            assert_eq!(serde_json::to_value(state).unwrap(), status);
            assert_eq!(serde_json::to_value(Execution::streamed(&ended, 0, 9)).unwrap()["status"], status);
        }
    }

    /// An entry says what its runs cost, added up across runs, and what its
    /// assistant said; an entry with neither carries no such fields.
    #[test]
    fn an_entry_keeps_what_its_runs_cost_and_what_its_assistant_said() {
        let store = ActivityStore::in_memory().unwrap();
        let money = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
        let plain = store.record(&request("ana", RequestedBy::Person)).unwrap();
        let json = |id: &str| serde_json::to_value(store.get(id, "public", "ana").unwrap().unwrap()).unwrap();
        assert!(json(&plain).get("cost_usd").is_none() && json(&plain).get("assistant_said").is_none(), "{}", json(&plain));

        let asked = store.record(&request("ana", RequestedBy::Assistant { delegation: None, label: None })).unwrap();
        store.set_assistant_said(&asked, "The card is finished.").unwrap();
        store.charge(&asked, &RunCost { cost_usd: money("0.0042"), unknown_cost_calls: 0 }).unwrap();
        let entry = json(&asked);
        assert_eq!(entry["assistant_said"], "The card is finished.");
        assert_eq!(entry["cost_usd"].as_f64(), Some(0.0042), "{entry}");
        assert!(entry.get("unknown_cost_calls").is_none(), "{entry}");
        // A second run of the same call adds to the first, exactly.
        store.charge(&asked, &RunCost { cost_usd: money("0.0008"), unknown_cost_calls: 1 }).unwrap();
        let entry = json(&asked);
        assert_eq!((entry["cost_usd"].as_f64(), entry["unknown_cost_calls"].as_u64()), (Some(0.005), Some(1)), "{entry}");
        let free = store.record(&request("ana", RequestedBy::Person)).unwrap();
        store.charge(&free, &RunCost { cost_usd: corvid_decimal::Decimal::ZERO, unknown_cost_calls: 0 }).unwrap();
        assert_eq!(json(&free)["cost_usd"].as_f64(), Some(0.0), "a run that spent nothing says $0, not nothing");
    }

    #[test]
    fn a_poisoned_lock_is_an_error_not_a_panic() {
        let store = std::sync::Arc::new(ActivityStore::in_memory().unwrap());
        let held = std::sync::Arc::clone(&store);
        let _ = std::thread::spawn(move || {
            let _guard = held.conn.lock().unwrap();
            panic!("the lock holder panicked");
        })
        .join();
        let error = store.record(&request("ana", RequestedBy::Person)).expect_err("a poisoned lock is reported");
        assert!(error.to_string().contains("poisoned"), "gets {error}");
    }
}
