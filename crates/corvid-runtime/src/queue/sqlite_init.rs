//! SQLite schema initialisation for the durable queue runtime —
//! slice 38 / persistent jobs surface, decomposed in Phase 20j-A2.
//!
//! Two private methods on [`DurableQueueRuntime`]:
//!
//! - `init` runs once on `open` / `open_in_memory`. Creates
//!   every table the queue needs (jobs, schedules, checkpoints,
//!   approvals, loop limits, stall policies, concurrency limits,
//!   audit events, etc.) idempotently, and adds the columns a queue
//!   written before them lacks, one opener at a time
//!   (`crate::sqlite_schema::prepare`).
//! - `seed_next_id` rehydrates the in-memory `next_id` counter
//!   from `MAX(id)` after `open` so a restart picks up where
//!   the previous instance left off.

use std::sync::atomic::Ordering;

use super::DurableQueueRuntime;
use crate::errors::RuntimeError;

impl DurableQueueRuntime {
    pub(super) fn init(&self) -> Result<(), RuntimeError> {
        let conn = self.conn.lock().unwrap();
        crate::sqlite_schema::prepare(&conn, |conn| {
            conn.execute_batch(
                "create table if not exists queue_jobs (
                    id text primary key,
                    task text not null,
                    payload_json text not null,
                    input_schema text,
                    status text not null,
                    attempts integer not null,
                    max_retries integer not null,
                    budget_usd real not null,
                    effect_summary text,
                    replay_key text,
                    idempotency_key text,
                    output_kind text,
                    output_fingerprint text,
                    failure_kind text,
                    failure_fingerprint text,
                    next_run_ms integer,
                    lease_owner text,
                    lease_expires_ms integer,
                    approval_id text,
                    approval_expires_ms integer,
                    approval_reason text,
                    created_ms integer not null,
                    updated_ms integer not null
                );
                create index if not exists queue_jobs_status on queue_jobs(status);
                create index if not exists queue_jobs_replay_key on queue_jobs(replay_key);
                create table if not exists queue_schedules (
                    id text primary key,
                    cron text not null,
                    zone text not null,
                    task text not null,
                    payload_json text not null,
                    max_retries integer not null,
                    budget_usd real not null,
                    effect_summary text,
                    replay_key_prefix text,
                    missed_policy text not null,
                    last_checked_ms integer not null,
                    last_fire_ms integer,
                    created_ms integer not null,
                    updated_ms integer not null
                );
                create index if not exists queue_schedules_task on queue_schedules(task);
                create table if not exists queue_schedule_fires (
                    event_id text primary key,
                    schedule_id text not null,
                    fire_ms integer not null,
                    job_id text not null,
                    created_ms integer not null
                );
                create unique index if not exists queue_schedule_fires_unique on queue_schedule_fires(schedule_id, fire_ms);
                create table if not exists queue_concurrency_limits (
                    scope text primary key,
                    max_leased integer not null,
                    updated_ms integer not null
                );
                create table if not exists queue_job_checkpoints (
                    id text primary key,
                    job_id text not null,
                    sequence integer not null,
                    kind text not null,
                    label text not null,
                    payload_json text not null,
                    payload_fingerprint text,
                    created_ms integer not null
                );
                create unique index if not exists queue_job_checkpoints_sequence on queue_job_checkpoints(job_id, sequence);
                create table if not exists queue_job_audit_events (
                    id text primary key,
                    job_id text not null,
                    event_kind text not null,
                    actor text not null,
                    approval_id text,
                    status_before text not null,
                    status_after text not null,
                    reason text,
                    created_ms integer not null
                );
                create index if not exists queue_job_audit_events_job on queue_job_audit_events(job_id, created_ms);
                create table if not exists queue_job_loop_limits (
                    job_id text primary key,
                    max_steps integer,
                    max_wall_ms integer,
                    max_spend_usd real,
                    max_tool_calls integer,
                    updated_ms integer not null
                );
                create table if not exists queue_job_loop_usage (
                    job_id text primary key,
                    steps integer not null,
                    wall_ms integer not null,
                    spend_usd real not null,
                    tool_calls integer not null,
                    updated_ms integer not null
                );
                create table if not exists queue_job_loop_heartbeats (
                    job_id text primary key,
                    actor text not null,
                    message text,
                    last_heartbeat_ms integer not null,
                    updated_ms integer not null
                );
                create table if not exists queue_job_stall_policies (
                    job_id text primary key,
                    stall_after_ms integer not null,
                    action text not null,
                    updated_ms integer not null
                );
                create table if not exists queue_controls (
                    name text primary key,
                    value text not null,
                    reason text,
                    updated_ms integer not null
                );",
            )?;
            // Columns a queue written before them gains here; existing
            // rows keep their data.
            for (table, column, declaration) in [
                ("queue_jobs", "input_schema", "text"),
                ("queue_jobs", "idempotency_key", "text"),
                ("queue_jobs", "output_kind", "text"),
                ("queue_jobs", "output_fingerprint", "text"),
                ("queue_jobs", "failure_kind", "text"),
                ("queue_jobs", "failure_fingerprint", "text"),
                ("queue_jobs", "next_run_ms", "integer"),
                ("queue_jobs", "lease_owner", "text"),
                ("queue_jobs", "lease_expires_ms", "integer"),
                ("queue_jobs", "approval_id", "text"),
                ("queue_jobs", "approval_expires_ms", "integer"),
                ("queue_jobs", "approval_reason", "text"),
                ("queue_schedules", "max_missed", "integer"),
            ] {
                crate::sqlite_schema::add_column_if_missing(conn, table, column, declaration)?;
            }
            super::identity::make(conn)?;
            // No two pending or active jobs share an idempotency key; jobs
            // without one (the column is null) coexist. Made after the
            // columns, so a queue written before the key had a column opens.
            // With the on-collision fallback to get_by_idempotency_key in
            // enqueue_typed_idempotent, the four-worker test in
            // tests/durability_corpus.rs shows duplicates collapse to one.
            conn.execute(
                "create unique index if not exists queue_jobs_idempotency_key on queue_jobs(idempotency_key) where idempotency_key is not null",
                [],
            )?;
            Ok(())
        })
        .map_err(|err| RuntimeError::Other(format!("failed to initialize durable queue: {err}")))
    }

    pub(super) fn seed_next_id(&self) -> Result<(), RuntimeError> {
        let next = self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "select coalesce(max(cast(substr(id, 5) as integer)), 0) from queue_jobs where id like 'job_%'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|err| RuntimeError::Other(format!("failed to seed durable queue ids: {err}")))?;
        self.next_id.store(next.max(0) as u64, Ordering::Relaxed);
        Ok(())
    }
}
