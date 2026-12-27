//! A model the program declares with its provider and the provider's id
//! for it (embeddings E1):
//!
//! ```corvid
//! model fast:
//!     provider: openai
//!     name: "gpt-4o-mini"
//! ```
//!
//! A prompt routes to `fast` by name. This adapter answers to that name and
//! hands the call to the provider's adapter with the provider's id, so the
//! request reaches OpenAI as `gpt-4o-mini` however the id is spelled. The
//! trace keeps the declared name, so a recording replays wherever the
//! declaration does. Before this, an adapter claimed a model only by its id's
//! prefix, so a declared model reached no provider.

use std::sync::Arc;

use futures::future::BoxFuture;

use crate::errors::RuntimeError;
use crate::llm::providers::ModelProvider;
use crate::llm::{LlmAdapter, LlmChunkStream, LlmRequestRef, LlmResponse};

pub struct DeclaredModel {
    name: String,
    model_id: String,
    provider: &'static ModelProvider,
    /// The provider's adapter, or `None` when it is not registered because
    /// its key is unset; a call then fails naming the key.
    target: Option<Arc<dyn LlmAdapter>>,
}

impl DeclaredModel {
    pub fn new(name: &str, model_id: &str, provider: &'static ModelProvider, target: Option<Arc<dyn LlmAdapter>>) -> Self {
        DeclaredModel { name: name.to_string(), model_id: model_id.to_string(), provider, target }
    }

    fn target(&self) -> Result<&Arc<dyn LlmAdapter>, RuntimeError> {
        self.target.as_ref().ok_or_else(|| RuntimeError::ModelKeyMissing {
            model: self.name.clone(),
            provider: self.provider.name.to_string(),
            key_vars: self.provider.key_vars.iter().map(|var| var.to_string()).collect(),
        })
    }
}

impl LlmAdapter for DeclaredModel {
    fn name(&self) -> &str {
        &self.name
    }

    fn handles(&self, model: &str) -> bool {
        model == self.name
    }

    fn serving_adapter_name(&self) -> &str {
        self.provider.adapter_name
    }

    /// Declared models are made from the registry after the runtime is
    /// built, so their providers already trust; this keeps one made
    /// earlier from keeping a client that does not.
    fn trusting(&self, trust: &crate::http_trust::HttpTrust) -> Option<Arc<dyn LlmAdapter>> {
        let target = self.target.as_ref()?.trusting(trust)?;
        Some(Arc::new(DeclaredModel::new(&self.name, &self.model_id, self.provider, Some(target))))
    }

    fn supports_tool_turns(&self) -> bool {
        self.target.as_ref().is_some_and(|target| target.supports_tool_turns())
    }

    fn batch(&self) -> Option<&dyn crate::llm::batch::BatchApi> {
        // With no key set, the call reaches `target()`, which names the key.
        match &self.target {
            None => Some(self),
            Some(target) => target.batch().map(|_| self as &dyn crate::llm::batch::BatchApi),
        }
    }

    fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let forwarded = req.with_model(&self.model_id);
            self.target()?.call(&forwarded).await
        })
    }

    fn stream<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmChunkStream, RuntimeError>> {
        Box::pin(async move {
            let forwarded = req.with_model(&self.model_id);
            self.target()?.stream(&forwarded).await
        })
    }
}

/// A declared model's batch API is its provider's, asked with the provider's
/// id for the model.
impl crate::llm::batch::BatchApi for DeclaredModel {
    fn submit<'a>(&'a self, req: &'a LlmRequestRef<'a>, custom_id: &'a str) -> BoxFuture<'a, Result<String, RuntimeError>> {
        Box::pin(async move {
            let forwarded = req.with_model(&self.model_id);
            let target = self.target()?;
            let api = target.batch().ok_or_else(|| RuntimeError::Other(format!("`{}` has no batch API", self.provider.name)))?;
            api.submit(&forwarded, custom_id).await
        })
    }

    fn find<'a>(&'a self, custom_id: &'a str) -> BoxFuture<'a, Result<Option<String>, RuntimeError>> {
        Box::pin(async move {
            let target = self.target()?;
            let api = target.batch().ok_or_else(|| RuntimeError::Other(format!("`{}` has no batch API", self.provider.name)))?;
            api.find(custom_id).await
        })
    }

    fn check<'a>(&'a self, req: &'a LlmRequestRef<'a>, batch_id: &'a str, custom_id: &'a str) -> BoxFuture<'a, Result<crate::llm::batch::BatchState, RuntimeError>> {
        Box::pin(async move {
            let forwarded = req.with_model(&self.model_id);
            let target = self.target()?;
            let api = target.batch().ok_or_else(|| RuntimeError::Other(format!("`{}` has no batch API", self.provider.name)))?;
            api.check(&forwarded, batch_id, custom_id).await
        })
    }
}
