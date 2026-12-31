//! `text_small.embed(text)` (embeddings E1): a declared embedding model,
//! called through its provider's embedder. The call is traced as a model
//! call named `text_small.embed`, with the provider's model as its identity,
//! so a replay serves the recorded vector without calling the provider and a
//! changed model diverges instead of answering with the old one. The
//! provider's answer is held to the model's `embeds: N`.

use std::sync::Arc;

use corvid_models::{TensorData, TensorValue};
use corvid_trace_schema::TraceEvent;

use super::paid_calls::PaidCall;
use super::Runtime;
use crate::errors::RuntimeError;
use crate::rag::{OllamaEmbedder, OpenAiEmbedder, RagEmbedder};
use crate::replay::ReplayedModelCall;
use crate::tracing::now_ms;

/// A declared embedding model: its provider, the provider's id for it, its
/// dimension, and the embedder that calls it.
pub struct EmbeddingModel {
    pub provider: String,
    pub model_id: String,
    pub dimension: u32,
    /// `None` when the provider's key is unset, or Corvid has no embedder
    /// for that provider; a call then fails by name.
    pub embedder: Option<Arc<dyn RagEmbedder>>,
}

impl EmbeddingModel {
    /// The model's identity in a trace: the provider and its id, hashed as a
    /// model file's contents are, so a changed model diverges on replay.
    pub fn identity(&self) -> String {
        crate::embedding_column::model_identity(&self.provider, &self.model_id)
    }
}

impl Runtime {
    /// Make the model the program declares as `name` an embedding model its
    /// `embed` calls reach (embeddings E1). An embedder already set for the
    /// name, as a test sets one, is kept.
    pub fn register_embedding_model(&self, name: &str, provider: &str, model_id: &str, dimension: u32) {
        let mut models = self.embedding_models.write().unwrap();
        if models.get(name).is_some_and(|model| model.embedder.is_some()) {
            return;
        }
        models.insert(
            name.to_string(),
            Arc::new(EmbeddingModel {
                provider: provider.to_string(),
                model_id: model_id.to_string(),
                dimension,
                embedder: embedder_for(provider, model_id, &self.http_trust),
            }),
        );
    }

    /// Make the sentence-transformers folder the program imports as `name`
    /// an embedding model its `embed` calls reach (embeddings E5). Its
    /// identity is the folder's, under [`LOCAL_PROVIDER`], so its vectors
    /// are stored, searched, traced and replayed as any embedding model's.
    ///
    /// [`LOCAL_PROVIDER`]: crate::embedding_column::LOCAL_PROVIDER
    pub fn register_local_embedding_model(&self, name: &str, encoder: Arc<corvid_models::SentenceEncoder>) {
        let model_id = encoder.identity().sha256.clone();
        let dimension = encoder.dimension();
        self.embedding_models.write().unwrap().insert(
            name.to_string(),
            Arc::new(EmbeddingModel {
                provider: crate::embedding_column::LOCAL_PROVIDER.to_string(),
                model_id,
                dimension,
                embedder: Some(Arc::new(LocalEmbedder { encoder })),
            }),
        );
    }

    /// Answer the embedding model `name` with `embedder`, as a test does
    /// against a fake server.
    pub fn set_embedder(&self, name: &str, provider: &str, model_id: &str, dimension: u32, embedder: Arc<dyn RagEmbedder>) {
        self.embedding_models.write().unwrap().insert(
            name.to_string(),
            Arc::new(EmbeddingModel { provider: provider.to_string(), model_id: model_id.to_string(), dimension, embedder: Some(embedder) }),
        );
    }

    /// The identity of the declared embedding model `name`, which each of
    /// its stored vectors carries, or `None` when no such model is
    /// registered.
    pub fn embedding_identity(&self, name: &str) -> Option<String> {
        self.embedding_models.read().unwrap().get(name).map(|model| model.identity())
    }

    /// Embed `text` with the declared model `name`.
    pub async fn embed(&self, name: &str, text: &str) -> Result<TensorValue, RuntimeError> {
        let label = format!("{name}.embed");
        let failed = |message: String| RuntimeError::AdapterFailed { adapter: label.clone(), message };
        let model = self
            .embedding_models
            .read()
            .unwrap()
            .get(name)
            .cloned()
            .ok_or_else(|| failed(format!("the model `{name}` was not registered as an embedding model")))?;
        let identity = model.identity();
        let recorded_input = vec![serde_json::Value::String(text.to_string())];
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label.clone(),
                format: "embedding".to_string(),
                sha256: identity.clone(),
                inputs: recorded_input.clone(),
                backend: Some(format!("{}:{}", model.provider, model.model_id)),
            });
        }
        let started = std::time::Instant::now();
        let live = || async {
            let embedder = model.embedder.as_ref().ok_or_else(|| missing_embedder(name, &model))?;
            let vectors = embedder.embed(&[text.to_string()]).await?;
            let [vector] = vectors.as_slice() else {
                return Err(failed(format!("the provider answered {} vectors for one text", vectors.len())));
            };
            let length = u32::try_from(vector.values.len()).unwrap_or(u32::MAX);
            if length != model.dimension {
                return Err(failed(format!(
                    "the provider answered a vector of {length} numbers, and the model declares `embeds: {}`",
                    model.dimension
                )));
            }
            TensorValue::new(vec![u64::from(length)], TensorData::Float32(vector.values.clone())).map_err(failed)
        };
        let read = |recorded: Vec<serde_json::Value>| {
            let [answer] = recorded.as_slice() else {
                return Err(failed(format!("the recorded call has {} answers, not one", recorded.len())));
            };
            TensorValue::from_json(answer).map_err(failed)
        };
        let answered = async { Ok(match self.replay_source()? {
            // In a durable job, a vector an earlier attempt was given is
            // served from the job's journal, and the provider is not asked.
            None => self.paid_once(PaidCall::Embedding, &label, &identity, &recorded_input, |vector: &TensorValue| Some(vec![vector.to_json()]), read, live).await?,
            Some(replay) => match replay.replay_model_call(&label, &identity, &recorded_input)? {
                ReplayedModelCall::Served(recorded) => read(recorded)?,
                ReplayedModelCall::CompareLive { step, recorded } => {
                    let fresh = live().await?;
                    replay.compare_model_outputs(step, &label, recorded, vec![fresh.to_json()]);
                    fresh
                }
            },
        }) }
        .await;
        let vector = self.recording_an_unusable_reply(&label, started, answered)?;
        let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ModelResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                model: label,
                outputs: vec![vector.to_json()],
                latency_ms,
                unusable: None,
            });
        }
        Ok(vector)
    }
}

/// The embedder for a provider Corvid embeds with, its key read from the
/// environment as the provider table names it, trusting what the program's
/// `[http] trust` names.
fn embedder_for(provider: &str, model_id: &str, trust: &crate::http_trust::HttpTrust) -> Option<Arc<dyn RagEmbedder>> {
    match provider {
        "openai" => {
            let key = crate::llm::providers::provider_named("openai")?.key_from_env()?;
            Some(Arc::new(OpenAiEmbedder::new(key, model_id).trusting(trust)))
        }
        "ollama" => Some(Arc::new(OllamaEmbedder::new(model_id).trusting(trust))),
        _ => None,
    }
}

/// Why an embedding model cannot be called: its provider's key is unset, or
/// Corvid does not yet embed with that provider.
fn missing_embedder(name: &str, model: &EmbeddingModel) -> RuntimeError {
    match crate::llm::providers::provider_named(&model.provider) {
        Some(provider) if matches!(model.provider.as_str(), "openai") => RuntimeError::ModelKeyMissing {
            model: name.to_string(),
            provider: provider.name.to_string(),
            key_vars: provider.key_vars.iter().map(|var| var.to_string()).collect(),
        },
        _ => RuntimeError::AdapterFailed {
            adapter: format!("{name}.embed"),
            message: format!("Corvid embeds with OpenAI and Ollama models for now, not `{}`", model.provider),
        },
    }
}

/// A sentence-transformers folder answering `embed` in-process, on a
/// blocking thread, as the tensor model calls do.
struct LocalEmbedder {
    encoder: Arc<corvid_models::SentenceEncoder>,
}

impl RagEmbedder for LocalEmbedder {
    fn provider(&self) -> &str {
        crate::embedding_column::LOCAL_PROVIDER
    }

    fn model(&self) -> &str {
        &self.encoder.identity().path
    }

    fn embed<'a>(&'a self, texts: &'a [String]) -> futures::future::BoxFuture<'a, Result<Vec<crate::rag::EmbeddingVector>, RuntimeError>> {
        Box::pin(async move {
            let encoder = self.encoder.clone();
            let texts = texts.to_vec();
            let label = encoder.identity().path.clone();
            let vectors = tokio::task::spawn_blocking(move || encoder.embed(&texts))
                .await
                .map_err(|error| RuntimeError::LocalModelFailed { model: label.clone(), message: error.to_string() })?
                // A vector that is not finite is an unusable reply `try` catches.
                .map_err(|error| super::local_model_errors::local_model_error(label, error))?;
            Ok(vectors.into_iter().enumerate().map(|(index, values)| crate::rag::EmbeddingVector { index, values }).collect())
        })
    }
}
