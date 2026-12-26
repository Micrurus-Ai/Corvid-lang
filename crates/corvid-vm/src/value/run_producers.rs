//! The producers of the streams a run left before their end, which that
//! run waits for before it completes.
//!
//! Dropping a stream only asks its producer task to stop. What the task
//! held is dropped when the scheduler next reaches it, and for a streamed
//! prompt that is where the call it left is recorded: its `llm.usage` and
//! its result. A run that completed first had its call after its
//! completion, or no call at all, and could not be replayed.
//!
//! Each run has its own list. It was once one list for the process, and a
//! run that finished first took another run's stopping producer to wait
//! for; the other run, finding nothing left, completed before its call was
//! recorded. A producer belongs to the run whose body spawned it, directly
//! or from inside another of its producers, so only that run waits for it.

use std::future::Future;
use std::sync::{Arc, Mutex};

use tokio::task::JoinHandle;

tokio::task_local! {
    /// The run whose body is executing on this task: set by the run around
    /// its body, and carried into every stream producer spawned under it.
    static CURRENT_RUN: Arc<RunProducers>;
}

/// One run's stream producers that were told to stop and may not have yet.
#[derive(Debug, Default)]
pub(crate) struct RunProducers {
    stopping: Mutex<Vec<JoinHandle<()>>>,
}

impl RunProducers {
    pub(crate) fn new() -> Arc<Self> {
        Arc::default()
    }

    /// Run `body` as this run's: every stream producer it spawns, and
    /// every producer those spawn, belongs to this run.
    pub(crate) async fn scope<F: Future>(self: &Arc<Self>, body: F) -> F::Output {
        CURRENT_RUN.scope(self.clone(), body).await
    }

    /// Spawn a stream's producer, owned by the run executing here, if any:
    /// returned with the task so the stream can hand it back when dropped.
    pub(crate) fn spawn(future: impl Future<Output = ()> + Send + 'static) -> (JoinHandle<()>, Option<Arc<Self>>) {
        let owner = CURRENT_RUN.try_with(Arc::clone).ok();
        let task = match owner.clone() {
            Some(run) => tokio::spawn(CURRENT_RUN.scope(run, future)),
            None => tokio::spawn(future),
        };
        (task, owner)
    }

    /// Tell a dropped stream's producer to stop, and keep it until it has,
    /// for [`Self::settle`].
    pub(crate) fn leave(&self, producer: JoinHandle<()>) {
        producer.abort();
        if !producer.is_finished() {
            self.stopping.lock().expect("run producers poisoned").push(producer);
        }
    }

    /// Wait until every producer this run left has stopped and released
    /// what it held, including any left while waiting: a producer that
    /// stops drops the streams it read, which leave their own producers
    /// here. Called before the run completes.
    pub(crate) async fn settle(&self) {
        loop {
            let waiting = std::mem::take(&mut *self.stopping.lock().expect("run producers poisoned"));
            if waiting.is_empty() {
                return;
            }
            for producer in waiting {
                // A stopped task ends with a cancellation, which is the point.
                let _ = producer.await;
            }
        }
    }
}
