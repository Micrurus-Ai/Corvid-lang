//! Which provider serves a model, and the key it reads (B43 SH-1b).
//!
//! The one rule. Each adapter's `handles()` calls the same model test
//! listed here; both tiers' wiring (`with_providers_from_env`), `corvid
//! doctor`, the deploy requirements and the missing-key error read this
//! table. Before, the interpreter's wiring left Gemini out entirely, native
//! wiring was written out twice, and doctor kept its own prefix list.

use std::sync::Arc;

use crate::llm::{anthropic, gemini, ollama, openai, openai_compat, LlmAdapter};
use crate::RuntimeBuilder;

/// A model provider Corvid calls directly.
pub struct ModelProvider {
    /// The provider's name, as errors and doctor print it.
    pub name: &'static str,
    /// The name a model declaration gives it, `provider: openai`; one of
    /// `corvid_types::MODEL_PROVIDERS`.
    pub id: &'static str,
    /// The name its adapter registers under.
    pub adapter_name: &'static str,
    /// The environment variables its key is read from, first set wins.
    /// Empty for a provider that needs no key.
    pub key_vars: &'static [&'static str],
    /// Whether a call cannot succeed without the key.
    pub key_required: bool,
    /// Whether it bills per token, so a model it serves needs a price under
    /// a `@budget` (model prices MP-2). `corvid_types::UNBILLED_MODEL_PROVIDERS`
    /// lists the ones that do not, and a test keeps the two the same.
    pub billed: bool,
    handles: fn(&str) -> bool,
    adapter: fn(String) -> Arc<dyn LlmAdapter>,
}

impl ModelProvider {
    /// Whether this provider serves `model`.
    pub fn handles(&self, model: &str) -> bool {
        (self.handles)(model)
    }

    /// The key from the environment: the first of `key_vars` that is set
    /// and not blank.
    pub fn key_from_env(&self) -> Option<String> {
        self.key_from(&|var| std::env::var(var).ok())
    }

    /// The key as `env` reads it: the first of `key_vars` set and not blank.
    pub fn key_from(&self, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
        self.key_vars.iter().find_map(|var| env(var).filter(|value| !value.trim().is_empty()))
    }
}

/// The error for a model no registered adapter serves, with `env` as the
/// environment. A known provider whose key is missing is named, with the
/// key to set; anything else is `NoAdapter`.
pub fn missing_adapter_error(model: &str, env: &dyn Fn(&str) -> Option<String>) -> crate::RuntimeError {
    match provider_for_model(model) {
        Some(provider) if provider.key_required && provider.key_from(env).is_none() => crate::RuntimeError::ModelKeyMissing {
            model: model.to_string(),
            provider: provider.name.to_string(),
            key_vars: provider.key_vars.iter().map(|var| var.to_string()).collect(),
        },
        _ => crate::RuntimeError::NoAdapter(model.to_string()),
    }
}

/// Every provider, in the order their adapters are registered.
pub static PROVIDERS: [ModelProvider; 5] = [
    ModelProvider { name: "Anthropic", id: "anthropic", adapter_name: "anthropic", key_vars: &["ANTHROPIC_API_KEY"], key_required: true, billed: true, handles: anthropic::handles_model, adapter: |key| Arc::new(anthropic::AnthropicAdapter::new(key)) },
    ModelProvider { name: "OpenAI", id: "openai", adapter_name: "openai", key_vars: &["OPENAI_API_KEY"], key_required: true, billed: true, handles: openai::handles_model, adapter: |key| Arc::new(openai::OpenAiAdapter::new(key)) },
    ModelProvider { name: "Gemini", id: "gemini", adapter_name: "gemini", key_vars: &["GOOGLE_API_KEY", "GEMINI_API_KEY"], key_required: true, billed: true, handles: gemini::handles_model, adapter: |key| Arc::new(gemini::GeminiAdapter::new(key)) },
    ModelProvider { name: "Ollama", id: "ollama", adapter_name: "ollama", key_vars: &[], key_required: false, billed: false, handles: ollama::handles_model, adapter: |_| Arc::new(ollama::OllamaAdapter::new()) },
    ModelProvider {
        name: "an OpenAI-compatible server",
        id: "openai_compat",
        adapter_name: "openai-compat",
        key_vars: &["OPENAI_COMPAT_API_KEY"],
        key_required: false,
        // A paid service or a local server: the source says which with a
        // price, `$0` included.
        billed: true,
        handles: openai_compat::handles_model,
        adapter: |key| Arc::new(openai_compat::OpenAiCompatibleAdapter::new(key)),
    },
];

/// The provider a model declaration names, `provider: openai`.
pub fn provider_named(id: &str) -> Option<&'static ModelProvider> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

/// The provider whose adapter registers as `adapter_name`.
pub fn provider_with_adapter(adapter_name: &str) -> Option<&'static ModelProvider> {
    PROVIDERS.iter().find(|provider| provider.adapter_name == adapter_name)
}

/// The provider that serves `model`, if Corvid calls one directly.
pub fn provider_for_model(model: &str) -> Option<&'static ModelProvider> {
    PROVIDERS.iter().find(|provider| provider.handles(model))
}

/// Register an adapter for every provider whose key is set, or which needs
/// none. A provider whose required key is unset is left out, so a call to
/// one of its models fails with `ModelKeyMissing`, naming the key, instead
/// of sending a request the provider would refuse.
/// The models a runtime answers with, the one wiring the interpreter and
/// native code both take: the test stand-in when `CORVID_TEST_MOCK_LLM=1`,
/// the project's recorded answers when it chose them (first run offline
/// B21; they are the model, so none has to be named), `CORVID_MODEL` as
/// the default model, then every provider.
pub fn with_model_wiring(
    mut builder: RuntimeBuilder,
    answers: Option<Arc<crate::llm::recorded::RecordedAnswers>>,
) -> RuntimeBuilder {
    if std::env::var("CORVID_TEST_MOCK_LLM").ok().as_deref() == Some("1") {
        builder = builder.llm(Arc::new(crate::llm::mock::EnvVarMockAdapter::from_env()));
    }
    if let Some(answers) = answers {
        builder = builder.llm(answers).default_model(crate::llm::recorded::RECORDED_ANSWERS);
    }
    if let Ok(model) = std::env::var("CORVID_MODEL") {
        builder = builder.default_model(&model);
    }
    with_providers_from_env(builder)
}

/// The variable `corvid run` hands a native binary the project's recorded
/// answers in (first run offline F3b). A built program or server run on
/// its own answers from them only when whoever starts it sets this too;
/// nothing sets it by default. The no-model message names it
/// ([`crate::errors::RuntimeError::NoModelConfigured`]).
pub const RECORDED_ANSWERS_DIR_ENV: &str = "CORVID_RECORDED_ANSWERS_DIR";

/// The variable `corvid run` hands a native binary the model the project
/// names for questions nobody recorded (`[models] unrecorded`), beside
/// [`RECORDED_ANSWERS_DIR_ENV`]. `corvid run` has checked the line before
/// it sets this, and only it sets it.
pub const UNRECORDED_MODEL_ENV: &str = "CORVID_UNRECORDED_MODEL";

/// The recorded answers `corvid run` handed this native binary, if any,
/// with the local model it named for what nobody recorded.
pub fn recorded_answers_from_env() -> Option<Arc<crate::llm::recorded::RecordedAnswers>> {
    let dir = std::env::var_os(RECORDED_ANSWERS_DIR_ENV)?;
    let unrecorded = std::env::var(UNRECORDED_MODEL_ENV).ok();
    Some(Arc::new(crate::llm::recorded::RecordedAnswers::for_project(std::path::PathBuf::from(dir), unrecorded.as_deref())))
}

pub fn with_providers_from_env(mut builder: RuntimeBuilder) -> RuntimeBuilder {
    for provider in &PROVIDERS {
        let key = provider.key_from_env();
        if provider.key_required && key.is_none() {
            continue;
        }
        builder = builder.llm((provider.adapter)(key.unwrap_or_default()));
    }
    builder
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The providers a model declaration may name are this table's, in
    /// its order: the checker's list and the runtime's cannot drift.
    /// The providers that do not bill are the checker's list of them, so
    /// the compile-time and run-time halves of MP-2 agree.
    #[test]
    fn the_unbilled_providers_are_the_checkers() {
        let unbilled: Vec<&str> = PROVIDERS.iter().filter(|provider| !provider.billed).map(|provider| provider.id).collect();
        assert_eq!(unbilled, corvid_types::UNBILLED_MODEL_PROVIDERS);
    }

    #[test]
    fn the_declarable_providers_are_this_tables() {
        let ids: Vec<&str> = PROVIDERS.iter().map(|provider| provider.id).collect();
        assert_eq!(ids, corvid_types::MODEL_PROVIDERS);
        for provider in &PROVIDERS {
            assert_eq!(provider_named(provider.id).map(|p| p.name), Some(provider.name));
        }
    }

    #[test]
    fn each_model_family_maps_to_one_provider_and_its_key() {
        let cases = [
            ("claude-sonnet-5-5", "Anthropic", "ANTHROPIC_API_KEY"),
            ("gpt-4o-mini", "OpenAI", "OPENAI_API_KEY"),
            ("o3", "OpenAI", "OPENAI_API_KEY"),
            ("gemini-2.5-pro", "Gemini", "GOOGLE_API_KEY"),
        ];
        for (model, name, key) in cases {
            let provider = provider_for_model(model).unwrap_or_else(|| panic!("{model}"));
            assert_eq!(provider.name, name, "{model}");
            assert_eq!(provider.key_vars[0], key, "{model}");
            assert!(provider.key_required, "{model}");
        }
        assert!(!provider_for_model("ollama:llama3").unwrap().key_required);
        assert!(provider_for_model("recorded").is_none());
    }

    /// The no-model message names the variable a built program reads its
    /// recorded answers from, since `CORVID_ANSWERS` and `corvid.toml` do not
    /// reach one. The message lives in `corvid-runtime-core`, below this
    /// crate, so the name is written there and held to this one here.
    #[test]
    fn the_no_model_message_names_how_a_built_program_reads_recorded_answers() {
        let message = crate::errors::RuntimeError::NoModelConfigured.to_string();
        assert!(message.contains(&format!("{RECORDED_ANSWERS_DIR_ENV} names that directory")), "{message}");
    }

    /// A missing key is named, with the provider, instead of "no adapter".
    #[test]
    fn a_missing_provider_key_is_named_in_the_error() {
        let nothing = |_: &str| None;
        let error = missing_adapter_error("gemini-2.5-pro", &nothing).to_string();
        assert!(error.contains("model `gemini-2.5-pro` is served by Gemini"), "{error}");
        assert!(error.contains("`GOOGLE_API_KEY` or `GEMINI_API_KEY`"), "{error}");
        let keyed = |var: &str| (var == "GEMINI_API_KEY").then(|| "k".to_string());
        assert!(matches!(missing_adapter_error("gemini-2.5-pro", &keyed), crate::RuntimeError::NoAdapter(_)));
        assert!(matches!(missing_adapter_error("my-own-model", &nothing), crate::RuntimeError::NoAdapter(_)));
    }

    /// No model is claimed by two providers, so the table and the
    /// registered adapters agree on who serves it.
    #[test]
    fn no_model_is_served_by_two_providers() {
        for model in ["claude-x", "gpt-x", "o1-x", "o1", "gemini-x", "ollama:x", "openai-compat:http://h/v1:m"] {
            let serving: Vec<&str> = PROVIDERS.iter().filter(|p| p.handles(model)).map(|p| p.name).collect();
            assert_eq!(serving.len(), 1, "{model}: {serving:?}");
        }
    }
}
