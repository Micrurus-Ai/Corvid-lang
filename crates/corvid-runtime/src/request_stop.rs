//! Ending a request that is past its declared time limit, for a program
//! run in this process (`corvid serve`).
//!
//! One request's [`RequestClock`] is shared by everyone who must keep it:
//! the server, which answers its caller at the limit; the interpreter,
//! which stops the program; and a streamed answer, which starts the wait
//! for each item. A run is ended in both of the ways one can be going on:
//!
//! - **waiting** (a model, a tool, a database, an item): [`RequestStop::late`]
//!   comes, and what it waited for is dropped;
//! - **working** (a loop that calls nothing): the program asks
//!   [`RequestStop::is_late`] between two steps, since nothing outside can
//!   stop work that never waits. It also gives way now and then
//!   ([`RequestStop::gives_way`]), so the thread it works on serves others
//!   and a run whose caller left can be dropped.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use crate::request_limit::{RequestClock, RequestLimit};

/// How long a program works before it gives way to other work on its
/// thread.
const GIVES_WAY_AFTER: Duration = Duration::from_millis(10);

/// One running request's limit and its clock.
#[derive(Debug)]
pub struct RequestStop {
    seconds: u64,
    clock: watch::Sender<RequestClock>,
    started: Instant,
    /// How many commits of the run are under way: each finishes whole
    /// ([`Self::finishes_whole`]).
    finishing: watch::Sender<usize>,
    /// When the program last gave way, in microseconds since `started`.
    gave_way: AtomicU64,
}

impl RequestStop {
    /// The clock of a request read just now, or `None` when `limit` sets
    /// no limit.
    pub fn started(limit: RequestLimit) -> Option<std::sync::Arc<Self>> {
        let started = Instant::now();
        limit.seconds().map(|seconds| {
            std::sync::Arc::new(Self {
                seconds,
                clock: watch::Sender::new(RequestClock::started(limit, started)),
                finishing: watch::Sender::new(0),
                started,
                gave_way: AtomicU64::new(0),
            })
        })
    }

    /// The declared limit, which the late request's sentence says.
    pub fn seconds(&self) -> u64 {
        self.seconds
    }

    /// Whether the request is past its limit now.
    pub fn is_late(&self) -> bool {
        self.clock.borrow().is_late(Instant::now())
    }

    /// Comes when the request is past its limit; never, while its clock is
    /// stopped or keeps being started again.
    pub async fn late(&self) {
        self.late_by(Duration::ZERO).await
    }

    /// Comes when the request has been past its limit for `longer`.
    pub async fn late_by(&self, longer: Duration) {
        let mut clock = self.clock.subscribe();
        loop {
            let deadline = clock.borrow_and_update().deadline();
            let moved = clock.changed();
            match deadline {
                Some(deadline) => tokio::select! {
                    biased;
                    _ = moved => {}
                    () = tokio::time::sleep_until((deadline + longer).into()) => return,
                },
                None => {
                    let _ = moved.await;
                }
            }
        }
    }

    /// What `work` gives, or `None` when the request runs out of time
    /// first and `work` is dropped where it waits, though never while
    /// something of the run must finish whole ([`Self::finishes_whole`]).
    pub async fn in_time<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        tokio::select! {
            biased;
            done = work => Some(done),
            () = async {
                self.late().await;
                // The sender is this limit's own, so it is never gone.
                let _ = self.finishing.subscribe().wait_for(|under_way| *under_way == 0).await;
            } => None,
        }
    }

    /// Hold the stop back until the returned value is dropped: for a
    /// commit, which once begun finishes whole, with the stop right after
    /// it. Cut off part way, nobody could say whether it was made.
    pub fn finishes_whole(&self) -> FinishesWhole<'_> {
        self.finishing.send_modify(|under_way| *under_way += 1);
        FinishesWhole(self)
    }

    /// A streamed answer handed its caller an item: nobody waits for the
    /// next one until the caller is ready for it ([`Self::next_is_awaited`]),
    /// so a caller who reads slowly never makes the program late.
    pub fn item_sent(&self) {
        self.clock.send_modify(RequestClock::held);
    }

    /// The wait for the next item starts, with the whole limit again.
    pub fn next_is_awaited(&self) {
        self.clock.send_modify(|clock| clock.resumed(Instant::now()));
    }

    /// Between two steps of a working program: gives way when it has
    /// worked for a while. Timers and connections are served before it goes
    /// on, which waking itself would not do.
    pub async fn gives_way(&self) {
        let now = u64::try_from(self.started.elapsed().as_micros()).unwrap_or(u64::MAX);
        if now.saturating_sub(self.gave_way.load(Ordering::Relaxed)) < GIVES_WAY_AFTER.as_micros() as u64 {
            return;
        }
        self.gave_way.store(now, Ordering::Relaxed);
        tokio::task::yield_now().await
    }
}

/// Holds a run's stop back while it lives ([`RequestStop::finishes_whole`]).
pub struct FinishesWhole<'a>(&'a RequestStop);

impl Drop for FinishesWhole<'_> {
    fn drop(&mut self) {
        self.0.finishing.send_modify(|under_way| *under_way -= 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_with_no_declared_limit_has_no_clock() {
        assert!(RequestStop::started(RequestLimit::Undeclared).is_none());
        assert!(RequestStop::started(RequestLimit::NoLimit).is_none());
    }

    #[tokio::test]
    async fn work_that_waits_past_the_limit_is_dropped() {
        let stop = RequestStop::started(RequestLimit::Seconds(1)).unwrap();
        assert_eq!(stop.in_time(async { 7 }).await, Some(7));
        let before = Instant::now();
        assert_eq!(stop.in_time(std::future::pending::<()>()).await, None);
        assert!(before.elapsed() < Duration::from_millis(1_500), "{:?}", before.elapsed());
        assert!(stop.is_late());
    }

    /// A commit begun before the limit finishes, and the run stops at the
    /// next thing it waits for.
    #[tokio::test]
    async fn what_must_finish_whole_is_not_cut_off() {
        let stop = RequestStop::started(RequestLimit::Seconds(1)).unwrap();
        let committed = std::cell::Cell::new(false);
        let run = async {
            {
                let _whole = stop.finishes_whole();
                tokio::time::sleep(Duration::from_millis(1_300)).await;
                committed.set(true);
            }
            std::future::pending::<()>().await
        };
        assert_eq!(stop.in_time(run).await, None);
        assert!(committed.get(), "the commit was cut off");
    }

    /// A caller slow to take an item does not make the program late, and
    /// the wait for the next item has the whole limit.
    #[tokio::test]
    async fn only_the_waits_between_items_are_counted() {
        let stop = RequestStop::started(RequestLimit::Seconds(1)).unwrap();
        stop.item_sent();
        tokio::time::sleep(Duration::from_millis(1_200)).await;
        assert!(!stop.is_late(), "nobody waits for an item");
        let waiting = stop.clone();
        let late = tokio::spawn(async move { waiting.late().await });
        tokio::task::yield_now().await;
        stop.next_is_awaited();
        let asked = Instant::now();
        late.await.unwrap();
        assert!(asked.elapsed() >= Duration::from_millis(990), "the next item had the whole limit: {:?}", asked.elapsed());
    }
}
