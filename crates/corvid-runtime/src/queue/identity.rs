//! Which queue a job is in, for what is recorded of the job outside it.
//!
//! A queue numbers its jobs from `job_1`. A job's table writes are recorded
//! in the program's own database (`crate::tables::job_record`), which
//! outlives a queue's file and may serve several queues. By the job's
//! number alone, the first job of a new queue was taken for the first job
//! of the one before it: a write with the same values was answered from the
//! old job's record and never made. So a queue has an identity of its own,
//! made with its file, and a record is under both.

use super::DurableQueueRuntime;
use crate::errors::RuntimeError;
use rusqlite::{params, Connection, OptionalExtension};

/// What a job's records are kept under in another database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordNames {
    /// The queue's identity and the job's number.
    pub(crate) name: String,
    /// The number alone, for a job that was in the queue before it had an
    /// identity: an earlier attempt of it may have recorded a write so.
    pub(crate) earlier: Option<String>,
}

/// Make the queue's identity where it has none, and keep how many jobs were
/// numbered before it. Inside the opening transaction of the queue's file,
/// so two processes opening it make one.
pub(super) fn make(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("create table if not exists queue_identity (id text not null, jobs_before integer not null)")?;
    conn.execute(
        "insert into queue_identity (id, jobs_before)
         select ?1, (select coalesce(max(cast(substr(id, 5) as integer)), 0) from queue_jobs where id like 'job_%')
         where not exists (select 1 from queue_identity)",
        params![crate::held_upload::random_name().unwrap_or_else(|_| crate::held_record::fresh_key())],
    )?;
    Ok(())
}

impl DurableQueueRuntime {
    /// What the records of the job `job_id` are kept under.
    pub(crate) fn record_names(&self, job_id: &str) -> Result<RecordNames, RuntimeError> {
        let (identity, jobs_before): (String, i64) = self
            .conn
            .lock()
            .unwrap()
            .query_row("select id, jobs_before from queue_identity limit 1", [], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()
            .map_err(|error| RuntimeError::Other(format!("failed to read which queue this is: {error}")))?
            .ok_or_else(|| RuntimeError::Other("this durable queue has no identity, which opening it makes".into()))?;
        let before = job_id.strip_prefix("job_").and_then(|number| number.parse::<i64>().ok()).is_some_and(|number| number <= jobs_before);
        Ok(RecordNames { name: format!("{identity}/{job_id}"), earlier: before.then(|| job_id.to_string()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn enqueue(queue: &DurableQueueRuntime) -> String {
        queue.enqueue("main", json!([]), 0, 0.0, None, None).unwrap().id
    }

    #[test]
    fn two_queues_name_their_first_jobs_apart_and_one_queue_alike() {
        let dir = tempfile::tempdir().unwrap();
        let queue = DurableQueueRuntime::open(dir.path().join("a.sqlite")).unwrap();
        let first = enqueue(&queue);
        let names = queue.record_names(&first).unwrap();
        assert!(names.name.ends_with("/job_1") && names.earlier.is_none(), "{names:?}");
        let again = DurableQueueRuntime::open(dir.path().join("a.sqlite")).unwrap();
        assert_eq!(again.record_names(&first).unwrap(), names, "the same queue, opened again");
        let other = DurableQueueRuntime::open(dir.path().join("b.sqlite")).unwrap();
        assert_ne!(other.record_names(&enqueue(&other)).unwrap(), names);
    }

    /// A queue written by an earlier release gains its identity when it is
    /// opened. The jobs it held then may have records under their number
    /// alone, and the ones after it have none.
    #[test]
    fn a_job_from_before_the_identity_keeps_its_earlier_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.sqlite");
        let queue = DurableQueueRuntime::open(&path).unwrap();
        let old = enqueue(&queue);
        drop(queue);
        Connection::open(&path).unwrap().execute_batch("drop table queue_identity").unwrap();
        let queue = DurableQueueRuntime::open(&path).unwrap();
        let new = enqueue(&queue);
        assert_eq!(queue.record_names(&old).unwrap().earlier.as_deref(), Some("job_1"));
        assert_eq!(queue.record_names(&new).unwrap().earlier, None);
    }
}
