use super::*;

impl DurableQueueRuntime {
    pub fn set_global_concurrency_limit(
        &self,
        limit: u64,
    ) -> Result<QueueConcurrencyLimit, RuntimeError> {
        self.set_concurrency_limit("global", limit)
    }

    pub fn set_task_concurrency_limit(
        &self,
        task: &str,
        limit: u64,
    ) -> Result<QueueConcurrencyLimit, RuntimeError> {
        if task.trim().is_empty() {
            return Err(RuntimeError::Other(
                "std.queue task concurrency limit name must not be empty".to_string(),
            ));
        }
        self.set_concurrency_limit(&format!("task:{task}"), limit)
    }

    pub fn list_concurrency_limits(&self) -> Result<Vec<QueueConcurrencyLimit>, RuntimeError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "select scope, max_leased, updated_ms from queue_concurrency_limits order by scope",
            )
            .map_err(|err| {
                RuntimeError::Other(format!("failed to prepare concurrency limit list: {err}"))
            })?;
        let rows = stmt
            .query_map([], |row| {
                Ok(QueueConcurrencyLimit {
                    scope: row.get(0)?,
                    limit: row.get::<_, i64>(1)? as u64,
                    updated_ms: row.get::<_, i64>(2)? as u64,
                })
            })
            .map_err(|err| {
                RuntimeError::Other(format!("failed to list concurrency limits: {err}"))
            })?;
        let mut limits = Vec::new();
        for row in rows {
            limits.push(row.map_err(|err| {
                RuntimeError::Other(format!("failed to decode concurrency limit: {err}"))
            })?);
        }
        Ok(limits)
    }

    fn set_concurrency_limit(
        &self,
        scope: &str,
        limit: u64,
    ) -> Result<QueueConcurrencyLimit, RuntimeError> {
        if limit == 0 {
            return Err(RuntimeError::Other(
                "std.queue concurrency limit must be at least 1".to_string(),
            ));
        }
        let now = now_ms();
        self.conn
            .lock()
            .unwrap()
            .execute(
                "insert into queue_concurrency_limits (scope, max_leased, updated_ms)
                 values (?1, ?2, ?3)
                 on conflict(scope) do update set max_leased = excluded.max_leased, updated_ms = excluded.updated_ms",
                params![scope, limit as i64, now as i64],
            )
            .map_err(|err| RuntimeError::Other(format!("failed to set concurrency limit: {err}")))?;
        Ok(QueueConcurrencyLimit {
            scope: scope.to_string(),
            limit,
            updated_ms: now,
        })
    }

    pub fn lease_next(
        &self,
        worker_id: impl Into<String>,
        ttl_ms: u64,
    ) -> Result<Option<QueueJob>, RuntimeError> {
        self.lease_next_at(worker_id, ttl_ms, now_ms())
    }

    pub fn lease_next_at(
        &self,
        worker_id: impl Into<String>,
        ttl_ms: u64,
        now: u64,
    ) -> Result<Option<QueueJob>, RuntimeError> {
        if self.is_paused()? {
            return Ok(None);
        }
        let worker_id = worker_id.into();
        if worker_id.trim().is_empty() {
            return Err(RuntimeError::Other(
                "std.queue lease worker id must not be empty".to_string(),
            ));
        }
        let lease_expires = now.saturating_add(ttl_ms.max(1));
        let lease_error = |err: rusqlite::Error| RuntimeError::Other(format!("failed to lease durable queue job: {err}"));
        let mut conn = self.conn.lock().unwrap();
        // An idle poll only reads: the queue is written to, and other
        // connections made to wait, only when a job can be leased.
        let any_ready: bool = conn
            .query_row(&format!("select exists(select 1 from queue_jobs where {READY_TO_LEASE})"), params![now as i64], |row| row.get(0))
            .map_err(lease_error)?;
        if !any_ready {
            return Ok(None);
        }
        // Choosing a job, counting the leases a concurrency limit allows
        // and taking the lease are one transaction that holds the
        // database's write lock from its start. Two workers, threads of
        // one process or connections of two, can then never both count
        // "one place free" and both take it. They were separate statements
        // once, and a declared limit could be exceeded.
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(lease_error)?;
        // The ready jobs, oldest first: their ids and tasks, not their
        // payloads.
        let ready: Vec<(String, String)> = {
            let mut stmt = tx
                .prepare(&format!("select id, task from queue_jobs where {READY_TO_LEASE} order by created_ms, id"))
                .map_err(lease_error)?;
            let rows = stmt.query_map(params![now as i64], |row| Ok((row.get(0)?, row.get(1)?))).map_err(lease_error)?;
            rows.collect::<Result<_, _>>().map_err(lease_error)?
        };
        if !concurrency_allows(&tx, None, now)? {
            return Ok(None);
        }
        // Nothing changes inside the transaction until a job is leased, so
        // each task's limit is counted once.
        let mut task_allows: BTreeMap<String, bool> = BTreeMap::new();
        for (id, task) in ready {
            let allowed = match task_allows.get(&task) {
                Some(allowed) => *allowed,
                None => {
                    let allowed = concurrency_allows(&tx, Some(&task), now)?;
                    task_allows.insert(task, allowed);
                    allowed
                }
            };
            if !allowed {
                continue;
            }
            tx.execute(
                "update queue_jobs
                 set status = 'leased', lease_owner = ?2, lease_expires_ms = ?3, updated_ms = ?4
                 where id = ?1",
                params![id, worker_id, lease_expires as i64, now as i64],
            )
            .map_err(lease_error)?;
            let job = Self::read_job(&tx, &id)?;
            tx.commit().map_err(lease_error)?;
            return Ok(job);
        }
        Ok(None)
    }

    pub fn complete_leased(
        &self,
        id: &str,
        worker_id: &str,
        output_kind: Option<String>,
        output_fingerprint: Option<String>,
    ) -> Result<QueueJob, RuntimeError> {
        let now = now_ms();
        let updated = self
            .conn
            .lock()
            .unwrap()
            .execute(
                "update queue_jobs
                 set status = 'succeeded', attempts = attempts + 1, output_kind = ?3, output_fingerprint = ?4,
                     next_run_ms = null, lease_owner = null, lease_expires_ms = null, updated_ms = ?5
                 where id = ?1 and status = 'leased' and lease_owner = ?2",
                params![id, worker_id, output_kind, output_fingerprint, now as i64],
            )
            .map_err(|err| RuntimeError::Other(format!("failed to complete leased queue job: {err}")))?;
        if updated == 0 {
            return Err(RuntimeError::Other(format!(
                "std.queue job `{id}` is not leased by `{worker_id}`"
            )));
        }
        self.get(id)?
            .ok_or_else(|| RuntimeError::Other(format!("std.queue job `{id}` not found")))
    }

    pub fn fail_leased(
        &self,
        id: &str,
        worker_id: &str,
        failure_kind: impl Into<String>,
        failure_fingerprint: impl Into<String>,
        base_delay_ms: u64,
    ) -> Result<QueueJob, RuntimeError> {
        self.fail_leased_with(id, worker_id, failure_kind, failure_fingerprint, &|attempts| base_delay_ms.saturating_mul(attempts))
    }

    /// [`Self::fail_leased`], with the wait before the next attempt given by
    /// `delay` from the number of attempts made, as an agent's declared
    /// `@retry(backoff: ...)` says (durable action runs).
    pub fn fail_leased_with(
        &self,
        id: &str,
        worker_id: &str,
        failure_kind: impl Into<String>,
        failure_fingerprint: impl Into<String>,
        delay: &dyn Fn(u64) -> u64,
    ) -> Result<QueueJob, RuntimeError> {
        self.finish_failed(id, worker_id, failure_kind.into(), failure_fingerprint.into(), Some(delay))
    }

    /// Fail the leased job `id` for good: it is dead-lettered now, whatever
    /// retries it has left, because no further attempt can succeed (its
    /// task names no agent of the program). It runs again only when
    /// someone requeues it (`corvid jobs retry`).
    pub fn dead_letter_leased(
        &self,
        id: &str,
        worker_id: &str,
        failure_kind: impl Into<String>,
        failure_fingerprint: impl Into<String>,
    ) -> Result<QueueJob, RuntimeError> {
        self.finish_failed(id, worker_id, failure_kind.into(), failure_fingerprint.into(), None)
    }

    /// Record a failed attempt at the leased job `id`: with `delay`, it
    /// waits for its next attempt while it has retries left; without, or
    /// with none left, it is dead-lettered.
    fn finish_failed(
        &self,
        id: &str,
        worker_id: &str,
        failure_kind: String,
        failure_fingerprint: String,
        delay: Option<&dyn Fn(u64) -> u64>,
    ) -> Result<QueueJob, RuntimeError> {
        let mut job = self
            .get(id)?
            .ok_or_else(|| RuntimeError::Other(format!("std.queue job `{id}` not found")))?;
        if job.status != QueueJobStatus::Leased || job.lease_owner.as_deref() != Some(worker_id) {
            return Err(RuntimeError::Other(format!(
                "std.queue job `{id}` is not leased by `{worker_id}`"
            )));
        }
        let now = now_ms();
        job.attempts = job.attempts.saturating_add(1);
        job.failure_kind = Some(failure_kind);
        job.failure_fingerprint = Some(failure_fingerprint);
        match delay {
            Some(delay) if job.attempts <= job.max_retries => {
                job.status = QueueJobStatus::RetryWait;
                job.next_run_ms = Some(now.saturating_add(delay(job.attempts)));
            }
            _ => {
                job.status = QueueJobStatus::DeadLettered;
                job.next_run_ms = None;
            }
        }
        let updated = self
            .conn
            .lock()
            .unwrap()
            .execute(
                "update queue_jobs
                 set status = ?3, attempts = ?4, failure_kind = ?5, failure_fingerprint = ?6,
                     next_run_ms = ?7, lease_owner = null, lease_expires_ms = null, updated_ms = ?8
                 where id = ?1 and status = 'leased' and lease_owner = ?2",
                params![
                    id,
                    worker_id,
                    job.status.as_str(),
                    job.attempts as i64,
                    job.failure_kind,
                    job.failure_fingerprint,
                    job.next_run_ms.map(|value| value as i64),
                    now as i64,
                ],
            )
            .map_err(|err| {
                RuntimeError::Other(format!("failed to fail leased queue job: {err}"))
            })?;
        if updated == 0 {
            return Err(RuntimeError::Other(format!(
                "std.queue job `{id}` is not leased by `{worker_id}`"
            )));
        }
        self.get(id)?
            .ok_or_else(|| RuntimeError::Other(format!("std.queue job `{id}` not found")))
    }
}

impl DurableQueueRuntime {
    /// Extend the lease `worker_id` holds on job `id` to `ttl_ms` from now,
    /// so a run that takes longer than one lease is never leased again by
    /// another worker while it runs (durable action runs DR-2). `false` when
    /// the worker no longer holds the lease.
    pub fn renew_lease(&self, id: &str, worker_id: &str, ttl_ms: u64) -> Result<bool, RuntimeError> {
        let now = now_ms();
        let updated = self
            .conn
            .lock()
            .unwrap()
            .execute(
                "update queue_jobs set lease_expires_ms = ?3, updated_ms = ?4
                 where id = ?1 and status = 'leased' and lease_owner = ?2",
                params![id, worker_id, now.saturating_add(ttl_ms.max(1)) as i64, now as i64],
            )
            .map_err(|err| RuntimeError::Other(format!("failed to renew a queue job's lease: {err}")))?;
        Ok(updated == 1)
    }

    /// Whether `worker_id` holds the lease on job `id` now.
    pub fn holds_lease(&self, id: &str, worker_id: &str) -> Result<bool, RuntimeError> {
        Ok(self.get(id)?.is_some_and(|job| job.status == QueueJobStatus::Leased && job.lease_owner.as_deref() == Some(worker_id)))
    }

    /// Keep why `worker_id` stopped work on job `id` it had leased: it no
    /// longer holds the lease (`crate::held_lease`). Written as the job's
    /// `lease_lost` audit event, naming what the job is now; the job itself
    /// is not changed, because it is not this worker's. Returns the reason.
    pub fn record_lease_lost(&self, id: &str, worker_id: &str) -> Result<String, RuntimeError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn
            .transaction()
            .map_err(|err| RuntimeError::Other(format!("failed to record a lost lease: {err}")))?;
        let job = Self::read_job(&tx, id)?;
        let (status_after, reason) = match &job {
            Some(job) if job.status == QueueJobStatus::Leased => match job.lease_owner.as_deref() {
                Some(owner) => ("leased", format!("the lease ran out before it was renewed, and `{owner}` took the job")),
                None => ("leased", "the lease ran out before it was renewed".to_string()),
            },
            Some(job) => (job.status.as_str(), format!("the job became `{}` while it ran", job.status.as_str())),
            None => ("missing", "the job is no longer in the queue".to_string()),
        };
        insert_job_audit_event(&tx, id, "lease_lost", worker_id, None, "leased", status_after, Some(&reason), now_ms())?;
        tx.commit().map_err(|err| RuntimeError::Other(format!("failed to record a lost lease: {err}")))?;
        Ok(reason)
    }

    /// The reason kept when `worker_id` last lost its lease on job `id`
    /// ([`Self::record_lease_lost`]), for the worker to say.
    pub fn lease_lost_reason(&self, id: &str, worker_id: &str) -> Option<String> {
        self.job_audit_events(id)
            .ok()?
            .into_iter()
            .rev()
            .find(|event| event.event_kind == "lease_lost" && event.actor == worker_id)
            .and_then(|event| event.reason)
    }

    /// Release a leased job that is waiting for something outside the
    /// program (batch requests BR-2): it runs again at `until_ms`, and its
    /// attempts are unchanged, because waiting is not failing.
    pub fn wait_leased(&self, id: &str, worker_id: &str, until_ms: u64, reason: impl Into<String>) -> Result<QueueJob, RuntimeError> {
        let now = now_ms();
        let reason = reason.into();
        let updated = self
            .conn
            .lock()
            .unwrap()
            .execute(
                "update queue_jobs
                 set status = ?3, next_run_ms = ?4, failure_kind = 'provider_wait', failure_fingerprint = ?5,
                     lease_owner = null, lease_expires_ms = null, updated_ms = ?6
                 where id = ?1 and status = 'leased' and lease_owner = ?2",
                params![id, worker_id, QueueJobStatus::ProviderWait.as_str(), until_ms as i64, reason, now as i64],
            )
            .map_err(|err| RuntimeError::Other(format!("failed to release a waiting queue job: {err}")))?;
        if updated == 0 {
            return Err(RuntimeError::Other(format!("std.queue job `{id}` is not leased by `{worker_id}`")));
        }
        self.get(id)?.ok_or_else(|| RuntimeError::Other(format!("std.queue job `{id}` not found")))
    }
}

fn read_concurrency_limit(conn: &Connection, scope: &str) -> Result<Option<u64>, RuntimeError> {
    let mut stmt = conn
        .prepare("select max_leased from queue_concurrency_limits where scope = ?1")
        .map_err(|err| {
            RuntimeError::Other(format!("failed to prepare concurrency limit read: {err}"))
        })?;
    let mut rows = stmt
        .query(params![scope])
        .map_err(|err| RuntimeError::Other(format!("failed to query concurrency limit: {err}")))?;
    if let Some(row) = rows
        .next()
        .map_err(|err| RuntimeError::Other(format!("failed to read concurrency limit: {err}")))?
    {
        Ok(Some(row.get::<_, i64>(0).map_err(|err| {
            RuntimeError::Other(format!("failed to decode concurrency limit: {err}"))
        })? as u64))
    } else {
        Ok(None)
    }
}

fn count_active_leases(
    conn: &Connection,
    task: Option<&str>,
    now: u64,
) -> Result<u64, RuntimeError> {
    let sql = if task.is_some() {
        "select count(*) from queue_jobs where status = 'leased' and coalesce(lease_expires_ms, 0) > ?1 and task = ?2"
    } else {
        "select count(*) from queue_jobs where status = 'leased' and coalesce(lease_expires_ms, 0) > ?1"
    };
    let count = if let Some(task) = task {
        conn.query_row(sql, params![now as i64, task], |row| row.get::<_, i64>(0))
    } else {
        conn.query_row(sql, params![now as i64], |row| row.get::<_, i64>(0))
    }
    .map_err(|err| RuntimeError::Other(format!("failed to count active leases: {err}")))?;
    Ok(count.max(0) as u64)
}

/// Which jobs can be leased at `?1`, as a condition on `queue_jobs`: one
/// waiting whose time has come, or one whose lease ran out.
const READY_TO_LEASE: &str = "((status in ('pending', 'retry_wait', 'provider_wait') and coalesce(next_run_ms, 0) <= ?1)
    or (status = 'leased' and coalesce(lease_expires_ms, 0) <= ?1))";

/// Whether a concurrency limit leaves room for one more lease at `now`:
/// the limit on `task`, or the queue's own for `None`. Asked inside the
/// transaction that takes the lease.
fn concurrency_allows(conn: &Connection, task: Option<&str>, now: u64) -> Result<bool, RuntimeError> {
    let scope = match task {
        Some(task) => format!("task:{task}"),
        None => "global".to_string(),
    };
    Ok(match read_concurrency_limit(conn, &scope)? {
        Some(limit) => count_active_leases(conn, task, now)? < limit,
        None => true,
    })
}

#[cfg(test)]
mod lease_renewal_tests {
    use super::*;

    #[test]
    fn a_renewed_lease_is_not_leased_again_and_only_its_holder_renews_it() {
        let queue = DurableQueueRuntime::open_in_memory().unwrap();
        let job = queue.enqueue("long", serde_json::json!([]), 0, 0.0, None, None).unwrap();
        let now = now_ms();
        queue.lease_next_at("first", 1_000, now).unwrap().expect("leased");
        assert!(queue.renew_lease(&job.id, "first", 60_000).unwrap());
        assert!(queue.lease_next_at("second", 1_000, now + 5_000).unwrap().is_none(), "the renewed lease still holds");
        assert!(!queue.renew_lease(&job.id, "second", 60_000).unwrap(), "only the holder renews");
    }
}
