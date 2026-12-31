//! Type system and effect checker.
//!
//! Walks a parsed, resolved `File` and validates type and effect rules.
//! The headline check is **approve-before-dangerous**: any call to a tool
//! declared `dangerous` must be preceded by a matching `approve` in the
//! same block, or compilation fails.
//!
//! See `ARCHITECTURE.md` §5–§6.

mod approval_reachability;
mod served_questions;
pub mod builtin_methods;
pub mod c_library_names;
pub mod checker;
pub mod config;
mod model_backend;
pub use model_backend::open_model_on_chosen_backend;
pub mod determinism;
pub mod duration_literal;
pub mod effects;
pub mod errors;
pub mod law_check;
pub mod model_table;
pub mod repl;
pub mod table_ops;
pub mod table_columns;
pub mod action_input;
pub mod delegation;
pub mod run_retention;
pub mod secret_answers;
pub mod webhook;
pub mod traces;
pub mod text_parameters;
pub mod type_receiver;
pub mod types;
mod scheduled_agent;
pub use scheduled_agent::{scheduled_agent, ScheduledAgent};

pub use checker::{
    FAN_OUT_MAX_LIMIT,
    approve_label_for, approver_agent_for_label, effect_registry_for, effect_registry_from, module_effect_registry,
    record_imported_method_calls, typecheck_with_models,
    typecheck, typecheck_with_config, typecheck_with_config_and_modules, typecheck_with_modules,
    Checked, ImportedCallKind, ImportedCallTarget, LocalPrompt,
};
pub use config::{
    CorvidConfig, CustomDimensionConfig, CustomDimensionMeta, DimensionConfigError,
    DimensionValueType, EffectSystemConfig, JobTier, JobsConfig, PackagePolicyConfig, BUILTIN_DIMENSION_NAMES,
    declared_python_library, python_library, PythonConfig, PythonLibrary,
};
pub use determinism::{
    classify_call_target, NondeterminismSource, NondeterministicBuiltin,
    KNOWN_NONDETERMINISTIC_BUILTINS,
};
pub use effects::{
    analyze_effects, module_agent_effects, check_grounded_returns, compose_dimension_public, compute_route_cost_with_types, compute_worst_case_cost, compute_worst_case_cost_with_types,
    format_numeric_dimension, render_cost_tree, AgentEffectSummary, ComposedProfile, ConstraintViolation, CostEstimate, CostImports,
    CostNodeKind, CostTreeNode, CostWarning, CostWarningKind, EffectProfile, EffectRegistry, MethodCalls,
    ProvenanceViolation,
};
pub use errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind, STOPS_COMPILING};
pub use model_table::{LoadedModel, ModelTable};
pub use law_check::{
    check_dimension, laws_for_rule, DimensionUnderTest, Law, LawCheckResult, Verdict,
    DEFAULT_SAMPLES,
};
pub use repl::type_source;
pub use builtin_methods::{
    builtin_method, builtin_method_on, builtin_type_method, builtin_type_receiver, decimal_rounding_mode, duration_reading_unit, failure_fields, is_hmac_key_type, json_error_fields, number_literal_text, refine_builtin_method_kind, refused_fields, regex_match_fields, segment_fields, text_chunk_fields, type_method,
    BuiltinMethodKind, BuiltinMethodSig, FAILURE_KIND_TYPE_ID, FAILURE_TYPE_ID, JSON_ERROR_TYPE_ID, REGEX_MATCH_TYPE_ID, RESPONSE_FIELDS, UPLOAD_FIELDS, UPLOAD_TYPE_ID,
    RESPONSE_RECORD_IDS, MODEL_OUTPUTS_RECORD_IDS, CONFLICT_RECORD_IDS, RANKED_RECORD_IDS, RESPONSE_TYPE_ID, SEGMENT_TYPE_ID, MODEL_OUTPUTS_TYPE_ID, RANKED_TYPE_ID, TEXT_CHUNK_TYPE_ID, REFUSED_TYPE_ID, RULE_CHECK_METHOD,
};
pub use table_ops::{table_call_target, table_decl, table_method_target, TableOp};
pub use type_receiver::{field_of_type_receiver, type_receiver, FieldOfType, TypeReceiver};
pub use builtin_methods::{CONFLICT_TYPE_ID, UNRESOLVED_DEF_ID};
pub use types::{ConflictCase, ConflictCases, EmbeddingOf, ImportedStructType, ModelOutputs, Type};
pub use duration_literal::duration_literal_value;

#[cfg(test)]
mod tests;

/// The providers a model declaration may name with `provider:`, each one
/// Corvid calls directly (embeddings E1). The runtime's provider table
/// (`corvid_runtime::llm::providers::PROVIDERS`) holds one entry for each,
/// in this order, and a test there keeps the two the same.
pub const MODEL_PROVIDERS: [&str; 5] = ["anthropic", "openai", "gemini", "ollama", "openai_compat"];

/// The providers of [`MODEL_PROVIDERS`] that do not bill per token, so a
/// model they serve needs no price under a `@budget` (model prices MP-2).
/// Ollama runs where the program runs. Every other provider bills, or may:
/// `openai_compat` can be a paid service or a local server, and the source
/// says which by declaring a price, `$0` included. The runtime's provider
/// table marks the same providers, and a test there keeps the two the same.
pub const UNBILLED_MODEL_PROVIDERS: [&str; 1] = ["ollama"];
