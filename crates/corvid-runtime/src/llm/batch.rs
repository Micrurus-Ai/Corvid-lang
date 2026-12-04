//! A provider's batch API, as an adapter offers it (batch requests BR-3):
//! submit one request under a custom id, find a batch again by that id, and
//! check a batch for its answer. A batch answers within hours at a lower
//! price; the runtime drives these steps from a durable job, which waits
//! between them without holding a worker.

use futures::future::BoxFuture;

use crate::errors::RuntimeError;
use crate::llm::{LlmRequestRef, LlmResponse};

/// Whether an HTTP status certainly means the provider took nothing: a
/// client error other than a timeout (408) or a conflict (409), which may
/// come after the request was accepted.
pub fn certainly_refused(status: u16) -> bool {
    (400..500).contains(&status) && status != 408 && status != 409
}

/// Where a submitted batch is.
#[derive(Debug, Clone)]
pub enum BatchState {
    /// Still running; the provider's count of finished and total requests,
    /// when it reports one.
    Running { finished: Option<u64>, total: Option<u64> },
    /// Answered: the call's response, with its usage.
    Answered(LlmResponse),
    /// Finished without an answer to this call, with the provider's reason.
    Failed(String),
}

/// What a provider that has a batch API offers. An adapter without one
/// returns `None` from [`crate::llm::LlmAdapter::batch`], and a `with batch`
/// call to it is refused by name.
pub trait BatchApi: Send + Sync {
    /// Submit `req` as a batch of one, under `custom_id`; the provider's
    /// batch id. A provider's certain refusal is
    /// [`RuntimeError::BatchNotSubmitted`], after which the runtime may
    /// submit again; any other error leaves it unknown whether the batch
    /// exists, and the runtime finds it before submitting again.
    fn submit<'a>(&'a self, req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>>;

    /// The batch submitted under `custom_id`, if any: how a job that stopped
    /// after submitting, before recording the batch id, finds its batch
    /// instead of submitting again. A provider whose batches cannot be found
    /// this way answers with an error saying so, so a batch is never paid
    /// for twice.
    fn find<'a>(&'a self, custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>>;

    /// Where the batch `batch_id` is, and its answer to `custom_id`, read as
    /// an answer to `req`, when it has one.
    fn check<'a>(&'a self, req: &'a LlmRequestRef<'a>, batch_id: &'a str, custom_id: &'a str) -> BoxFuture<'a, Result<BatchState, RuntimeError>>;
}
