/// What this server is doing as it starts, said when the start is slow.
///
/// Before it listens, a server checks its handlers, records its start,
/// checks Python and starts the runner that holds it, checks its tables
/// and opens its port, and most of those start a runner. On a busy machine,
/// or the first time a new build runs, that has taken tens of seconds with
/// nothing in the log, which reads as a server that hung. So a start that
/// has not listened after a few seconds says which step it is on, and says
/// so again every few seconds after, until it listens. A quick start says
/// nothing more than it did.
mod start_progress {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// How long a start runs before it first says what it is doing.
    const FIRST: Duration = Duration::from_secs(3);
    /// How often it says so again while it is still starting.
    const AGAIN: Duration = Duration::from_secs(10);

    /// The step the start is on; `None` once it listens.
    static STEP: Mutex<Option<&'static str>> = Mutex::new(None);

    fn set(step: Option<&'static str>) {
        *STEP.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = step;
    }

    /// Begin the start at its first step, and watch it.
    pub fn begin(first: &'static str) {
        set(Some(first));
        let started = Instant::now();
        let _ = std::thread::Builder::new().name("corvid-start-progress".into()).spawn(move || {
            let mut next = FIRST;
            loop {
                std::thread::sleep(Duration::from_millis(200));
                // Said while the step is held, so a line is never said
                // after the start ended: `done` waits for it.
                let step = STEP.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let Some(doing) = *step else { return };
                let elapsed = started.elapsed();
                if elapsed >= next {
                    say!("corvid: still starting, {} s in: {doing}", elapsed.as_secs());
                    next += AGAIN;
                }
            }
        });
    }

    /// The start has moved on to `doing`.
    pub fn step(doing: &'static str) {
        set(Some(doing));
    }

    /// The start is over: the server listens.
    pub fn done() {
        set(None);
    }
}
