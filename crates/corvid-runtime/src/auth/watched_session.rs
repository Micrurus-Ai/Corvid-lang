//! A session watched for as long as something it opened stays open: a
//! browser's live socket under `corvid serve`, or the listening runner of a
//! built server (`docs/proposals/live-routes-in-a-built-server.md`). One
//! definition of when a watched session has changed or ended, for both.

use super::{SessionAuthRuntime, SessionObservation, SessionState};
use crate::errors::RuntimeError;
use std::{sync::Arc, time::Duration};
use tokio::sync::watch;

/// How a watched session stands after a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionCheck {
    /// As it was: what it opened may go on.
    Unchanged,
    /// Still valid, but its authority may differ: everything it opened is
    /// authorized again.
    Changed,
    /// Signed out, revoked, rotated or expired: everything it opened ends.
    Ended,
    /// The session store could not be read.
    Unreadable,
}

/// One session cookie under watch: its validated observation and the
/// local notifications of its changes.
pub struct WatchedSession {
    auth: Arc<SessionAuthRuntime>,
    token: String,
    trace: fn() -> String,
    clock: fn() -> u64,
    observed: SessionObservation,
    updates: watch::Receiver<SessionState>,
}

impl WatchedSession {
    /// Validate the cookie's `token` and start watching it; an invalid one
    /// is refused. Each validation is audited under a new name from
    /// `trace`. Must be called inside Tokio, which times the session's
    /// expiry.
    pub fn watch(auth: Arc<SessionAuthRuntime>, token: String, trace: fn() -> String, clock: fn() -> u64) -> Result<Self, RuntimeError> {
        let (observed, updates) = auth.watch_session_cookie(&token, &trace(), clock)?;
        Ok(Self { auth, token, trace, clock, observed, updates })
    }

    /// Check the session against the durable store, which another process
    /// may have changed, and the local notifications. A change validates
    /// it again from the start.
    pub fn check(&mut self) -> SessionCheck {
        if *self.updates.borrow() == SessionState::Active {
            match self.observed.is_current() {
                Ok(true) => return SessionCheck::Unchanged,
                Ok(false) => {}
                Err(_) => return SessionCheck::Unreadable,
            }
        }
        match self.auth.watch_session_cookie(&self.token, &(self.trace)(), self.clock) {
            Ok((observed, updates)) => {
                (self.observed, self.updates) = (observed, updates);
                SessionCheck::Changed
            }
            Err(_) => SessionCheck::Ended,
        }
    }

    /// Wait until the session may have changed: a local notification, or
    /// at most a second, so a change made by another process is found
    /// within a second.
    pub async fn changed(&mut self) {
        let delay = Duration::from_millis(self.observed.remaining_ms().min(1000));
        tokio::select! {
            _ = self.updates.changed() => {}
            _ = tokio::time::sleep(delay) => {}
        }
    }

    /// The current observation, to send only while it holds.
    pub fn observation(&self) -> &SessionObservation {
        &self.observed
    }
}
