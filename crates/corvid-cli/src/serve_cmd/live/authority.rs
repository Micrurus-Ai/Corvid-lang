//! Observe the same durable cookie and actor authority that HTTP handlers use.
use corvid_runtime::{
    auth::{SessionCheck, WatchedSession},
    SessionAuthRuntime,
};
use std::sync::Arc;

pub(super) struct Authority {
    session: WatchedSession,
}

fn trace() -> String {
    format!("live-auth-{}", crate::serve_auth::pkce::random_token())
}

impl Authority {
    pub(super) fn observe(
        auth: Arc<SessionAuthRuntime>,
        token: String,
    ) -> Result<Self, axum::http::StatusCode> {
        let session = WatchedSession::watch(auth, token, trace, crate::serve_cmd::epoch_ms)
            .map_err(|_| axum::http::StatusCode::UNAUTHORIZED)?;
        Ok(Self { session })
    }

    /// True when every active query needs to be authorized again.
    pub(super) fn refresh(&mut self) -> Result<bool, u16> {
        match self.session.check() {
            SessionCheck::Unchanged => Ok(false),
            SessionCheck::Changed => Ok(true),
            SessionCheck::Ended => Err(1008),
            SessionCheck::Unreadable => Err(1011),
        }
    }

    pub(super) async fn changed(&mut self) {
        self.session.changed().await
    }

    pub(super) fn enqueue_if_current(&self, send: impl FnOnce() -> Result<(), u16>) -> Result<bool, u16> {
        self.session
            .observation()
            .while_current(send)
            .map_err(|_| 1011u16)?
            .transpose().map(|sent| sent.is_some())
    }
}
