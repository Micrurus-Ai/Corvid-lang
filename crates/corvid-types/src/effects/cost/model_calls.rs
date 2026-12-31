//! The model calls a prompt makes, with their token bounds, and the bound
//! of a whole cost tree under a pricing table (model prices MP-4a).
//!
//! The compiler sets the token and call bounds; the price comes later, from
//! whoever prices the tree: `corvid serve` with the deployment's effective
//! prices and default model, a build with the declared prices. So the page,
//! an assistant and the runtime price a call the same way.
//!
//! A bound is an upper bound: the real cost never exceeds it. Where no sound
//! bound exists, the bound is unknown, with each reason, never guessed:
//! - **output tokens** are bounded by the `max_tokens` the request carries,
//!   by the one rule the runtime sends it by (`corvid_ast::call_token_limit`):
//!   the prompt's own, else the limit of the model the call goes to. A call
//!   that goes to one of several models is priced at each one's own limit and
//!   price, and takes the dearest; a model with no limit leaves the bound
//!   unknown, naming it;
//! - **input tokens** by bytes of UTF-8, since every supported tokenizer
//!   makes at most one token per byte: the template's fixed text exactly,
//!   each argument it places by its widest JSON form, and a fixed allowance
//!   for the chat framing;
//! - **images** by each model's published ceiling for one image
//!   (`corvid_ast::image_token_ceiling`), which the pricer reads for the
//!   model a call goes to; a model with no published ceiling leaves the
//!   bound unknown, naming it.

use super::super::amount::{self, Decimal};
use corvid_ast::prompt_template::{template_parts, TemplatePart};
use corvid_ast::{PromptDecl, Refinement, TypeRef};
use std::collections::BTreeMap;

/// Tokens allowed for the chat framing of each message (its role and the
/// provider's markers around it), and for a request as a whole.
pub const MESSAGE_FRAMING_TOKENS: u64 = 16;
pub const REQUEST_FRAMING_TOKENS: u64 = 64;

/// The widest JSON forms of the scalars a template can place: an `Int`'s
/// is `-9223372036854775808`, a `Float`'s longest shortest form is 24
/// characters (`-2.2250738585072014e-308`), a `Bool`'s is `false`, and an
/// absent `Option` is `null`.
const INT_JSON_BYTES: u64 = 20;
const FLOAT_JSON_BYTES: u64 = 24;
const BOOL_JSON_BYTES: u64 = 5;
const NULL_JSON_BYTES: u64 = 4;
/// A character of a `String` in its JSON form: at most 6 bytes (`\u0000`),
/// with 2 more for the quotes.
const STRING_JSON_BYTES_PER_CHAR: u64 = 6;
const STRING_JSON_QUOTES: u64 = 2;

/// Which model a call is made to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CallModel {
    Named(String),
    /// One of these, chosen per call (`route`, `rollout`): the dearest
    /// bounds it.
    DearestOf(Vec<String>),
    /// The deployment's default model: the prompt names none.
    DeploymentDefault,
}

/// One model call a run of a prompt makes, `times` times.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelCall {
    pub model: CallModel,
    pub input_tokens: u64,
    /// The most tokens the answer can take: the limit the request carries.
    /// Of several models one is chosen from, the largest of their limits.
    pub output_tokens: u64,
    /// Each model's own limit, by its name, where the call goes to one of
    /// several whose limits differ. The pricer counts each at its own, so a
    /// dear model with a small limit is not priced at a cheap one's large
    /// one. Empty where `output_tokens` is every model's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub output_tokens_by_model: BTreeMap<String, u64>,
    /// The call asks for a structured reply, so its schema is sent too; the
    /// pricer adds the schema's tokens, which it can count exactly.
    pub structured_reply: bool,
    /// The call goes through the provider's batch API (`with batch`, batch
    /// requests BR-3), so it is priced at the model's batch prices.
    pub batch: bool,
    pub times: u64,
    /// The images the call sends. The pricer counts each at the ceiling of
    /// the model the call goes to ([`Pricing::image_tokens`]), since the
    /// count depends on the model. Absent in a plan written before images
    /// were counted, where an image left the bound unknown.
    #[serde(default)]
    pub images: u64,
}

impl ModelCall {
    /// The most tokens the answer can take when `model` gives it.
    pub fn output_tokens_of(&self, model: &str) -> u64 {
        self.output_tokens_by_model.get(model).copied().unwrap_or(self.output_tokens)
    }
}

/// Why a bound is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownKind {
    NoMaxTokens,
    NoMaxLength,
    UnpricedModel,
    UnboundedLoop,
    UnboundedHistory,
    ImageInput,
    ToolResults,
    ReplyFedBack,
    ModelChosenAtRunTime,
    Recursion,
    ModuleNotLoaded,
    ReplySchemaNotMeasured,
    /// The `corvid.toml` that prices the calls could not be read.
    ConfigurationUnreadable,
    /// The estimate has no bound for a cause the tree does not name: never
    /// expected, kept so a bound is never reported known when it is not.
    Unbounded,
}

impl UnknownKind {
    /// The name the contract carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoMaxTokens => "no_max_tokens",
            Self::NoMaxLength => "no_max_length",
            Self::UnpricedModel => "unpriced_model",
            Self::UnboundedLoop => "unbounded_loop",
            Self::UnboundedHistory => "unbounded_history",
            Self::ImageInput => "image_input",
            Self::ToolResults => "tool_results",
            Self::ReplyFedBack => "reply_fed_back",
            Self::ModelChosenAtRunTime => "model_chosen_at_run_time",
            Self::Recursion => "recursion",
            Self::ModuleNotLoaded => "module_not_loaded",
            Self::ReplySchemaNotMeasured => "reply_schema_not_measured",
            Self::ConfigurationUnreadable => "configuration_unreadable",
            Self::Unbounded => "unbounded",
        }
    }
}

/// One reason a bound is unknown: what kind, which declaration, and a
/// sentence for a person.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UnknownReason {
    pub kind: UnknownKind,
    /// The declaration: its name, qualified by its module's path when it is
    /// imported (`billing.cor::summarize`).
    pub subject: String,
    pub message: String,
}

impl UnknownReason {
    fn new(kind: UnknownKind, subject: &str, message: String) -> Self {
        Self { kind, subject: subject.to_string(), message }
    }
}

/// The model calls one run of a prompt makes, or why they cannot be bounded.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct PromptCalls {
    pub calls: Vec<ModelCall>,
    pub unknown: Vec<UnknownReason>,
}

impl PromptCalls {
    /// No calls that can be bounded, for `reason`: a step whose cost is not known.
    pub fn unknown(kind: UnknownKind, subject: &str, message: String) -> Self {
        Self { calls: Vec::new(), unknown: vec![UnknownReason::new(kind, subject, message)] }
    }
}

/// The model calls one run of `prompt` makes, with their token bounds.
///
/// `model_limit` answers a declared model's own `max_tokens:` by the name
/// a prompt names it by, as the runtime finds it when it sends a request.
pub fn prompt_calls(prompt: &PromptDecl, model_limit: &dyn Fn(&str) -> Option<u64>) -> PromptCalls {
    // An `adversarial` check sends no request of its own; its three stages
    // are prompts, each a step of the cost tree with calls of its own.
    if prompt.adversarial.is_some() {
        return PromptCalls::default();
    }
    let name = prompt.name.name.as_str();
    let mut unknown = Vec::new();
    // Why a reply has no length bound; said before the other reasons, as
    // a reader meets a prompt's limit first.
    let mut no_limit = Vec::new();
    let input_tokens = input_bound(prompt, &mut unknown);
    // Every call is counted as sending the prompt's images: each model it
    // can reach, and an escalation, is sent them, the most a parameter
    // that holds them can.
    let mut images: u64 = 0;
    for param in &prompt.params {
        match images_held(&param.ty, param.refinement.as_ref()) {
            HeldImages::None => {}
            HeldImages::AtMost { images: held, .. } => images = images.saturating_add(held),
            HeldImages::Unbounded => unknown.push(UnknownReason::new(
                UnknownKind::NoMaxLength,
                name,
                format!(
                    "Prompt {name} sends the images of {}, a {} with no maximum length; declare one with `where len_between(1, N)`.",
                    param.name.name,
                    param.ty.source_text()
                ),
            )),
        }
    }
    if prompt.params.iter().any(|param| matches!(param.ty, TypeRef::Function { .. })) {
        unknown.push(UnknownReason::new(
            UnknownKind::ToolResults,
            name,
            format!("Prompt {name} calls tools, and their results go back to the model with no length bound."),
        ));
    }
    if prompt.stream.repair.is_some() || prompt.stream.judged.is_some() {
        unknown.push(UnknownReason::new(
            UnknownKind::ReplyFedBack,
            name,
            format!("Prompt {name} sends the model's reply back to a model (repair or a judge), and a reply's bytes have no bound."),
        ));
    }
    if let Some(stronger) = &prompt.stream.escalate_to {
        unknown.push(UnknownReason::new(
            UnknownKind::ReplyFedBack,
            name,
            format!("Prompt {name} hands a weak answer to model {} to continue (`escalate_to`), and a reply's bytes have no bound.", stronger.name),
        ));
    }
    // Either requirement alone has the runtime pick the cheapest model that
    // meets it, which need not be the deployment's default.
    let required = [(&prompt.capability_required, "capability"), (&prompt.output_format_required, "output format")];
    if let Some((_, by)) = required.iter().find(|(required, _)| required.is_some()).filter(|_| prompt.named_models().is_empty()) {
        unknown.push(UnknownReason::new(
            UnknownKind::ModelChosenAtRunTime,
            name,
            format!("Prompt {name} picks a model by {by} when it runs, so its price is not known before."),
        ));
    }
    let mut call = |model: CallModel| {
        let (output_tokens, output_tokens_by_model) = output_bound(prompt, &model, model_limit, &mut no_limit);
        ModelCall {
            model,
            input_tokens,
            output_tokens,
            output_tokens_by_model,
            structured_reply: !is_text_reply(&prompt.return_ty),
            batch: prompt.stream.batch.is_some(),
            times: 1,
            images,
        }
    };
    let mut calls = Vec::new();
    if let Some(ensemble) = &prompt.ensemble {
        calls.extend(ensemble.models.iter().map(|model| call(CallModel::Named(model.name.clone()))));
        calls.extend(ensemble.disagreement_escalation.iter().map(|model| call(CallModel::Named(model.name.clone()))));
    } else if let Some(progressive) = &prompt.progressive {
        calls.extend(progressive.stages.iter().map(|stage| call(CallModel::Named(stage.model.name.clone()))));
    } else if let Some(route) = &prompt.route {
        calls.push(call(CallModel::DearestOf(route.arms.iter().map(|arm| arm.model.name.clone()).collect())));
    } else if let Some(rollout) = &prompt.rollout {
        calls.push(call(CallModel::DearestOf(vec![rollout.variant.name.clone(), rollout.baseline.name.clone()])));
    } else {
        calls.push(call(CallModel::DeploymentDefault));
    }
    // A reply below the confidence floor escalates to one more model.
    if let Some(model) = &prompt.stream.escalate_to {
        calls.push(call(CallModel::Named(model.name.clone())));
    }
    no_limit.append(&mut unknown);
    PromptCalls { calls, unknown: no_limit }
}

/// The most tokens the answer to one call of `prompt` can take: the limit
/// its request carries (`corvid_ast::call_token_limit`). For a call that
/// goes to one of several models, that is the largest of their limits, with
/// each one's own where they differ. Where a request carries none, the
/// answer has no bound here, and `no_limit` gains the reason, once, naming
/// the model that sets none.
fn output_bound(
    prompt: &PromptDecl,
    model: &CallModel,
    model_limit: &dyn Fn(&str) -> Option<u64>,
    no_limit: &mut Vec<UnknownReason>,
) -> (u64, BTreeMap<String, u64>) {
    let name = prompt.name.name.as_str();
    let own = prompt.stream.max_tokens;
    let mut missing = |message: String| {
        if !no_limit.iter().any(|reason| reason.message == message) {
            no_limit.push(UnknownReason::new(UnknownKind::NoMaxTokens, name, message));
        }
    };
    let models: &[String] = match model {
        CallModel::Named(model) => std::slice::from_ref(model),
        CallModel::DearestOf(models) => models,
        // The request of a prompt that names no model carries no model's
        // limit, whichever model the deployment answers it with.
        CallModel::DeploymentDefault => &[],
    };
    if models.is_empty() {
        let limit = corvid_ast::call_token_limit(own, None).unwrap_or_else(|| {
            missing(format!("Prompt {name} has no max_tokens, so its reply has no length bound."));
            0
        });
        return (limit, BTreeMap::new());
    }
    let mut by_model = BTreeMap::new();
    for model in models {
        match corvid_ast::call_token_limit(own, model_limit(model)) {
            Some(limit) => {
                by_model.insert(model.clone(), limit);
            }
            None => missing(format!(
                "Neither prompt {name} nor model {model}, which it can be sent to, sets max_tokens, so its reply has no length bound. Give the prompt `with max_tokens N`, or the model its own `max_tokens: N` where it is declared."
            )),
        }
    }
    let largest = by_model.values().copied().max().unwrap_or(0);
    if by_model.values().all(|limit| *limit == largest) {
        by_model.clear();
    }
    (largest, by_model)
}

/// A `String` reply is text; any other is asked for with a schema.
fn is_text_reply(ty: &TypeRef) -> bool {
    match ty {
        TypeRef::Named { name, .. } => name.name == "String",
        TypeRef::Generic { name, args, .. } if name.name == "Stream" || name.name == "Grounded" => {
            args.first().is_some_and(is_text_reply)
        }
        _ => false,
    }
}

/// The input tokens of one call: the templates' bytes with each placed
/// argument at its widest, and the framing.
fn input_bound(prompt: &PromptDecl, unknown: &mut Vec<UnknownReason>) -> u64 {
    let name = prompt.name.name.as_str();
    let names: Vec<&str> = prompt.params.iter().map(|param| param.name.name.as_str()).collect();
    let templates: Vec<&str> = if prompt.messages.is_empty() {
        vec![prompt.template.as_str()]
    } else {
        prompt.messages.iter().map(|message| message.template.as_str()).collect()
    };
    let mut bytes: u64 = 0;
    let mut reported = std::collections::HashSet::new();
    for template in &templates {
        for part in template_parts(template, &names) {
            match part {
                TemplatePart::Text(text) => bytes = bytes.saturating_add(text.len() as u64),
                TemplatePart::Param(index) => {
                    let param = &prompt.params[index];
                    match placed_bytes(&param.ty, param.refinement.as_ref()) {
                        Some(widest) => bytes = bytes.saturating_add(widest),
                        None if reported.insert(index) => unknown.push(unplaceable(name, &param.name.name, &param.ty)),
                        None => {}
                    }
                }
            }
        }
    }
    for param in &prompt.params {
        if is_history(&param.ty) {
            unknown.push(UnknownReason::new(
                UnknownKind::UnboundedHistory,
                name,
                format!("Prompt {name} sends the conversation history {}, which no length bounds.", param.name.name),
            ));
        }
    }
    let messages = templates.len() as u64;
    bytes
        .saturating_add(messages.saturating_mul(MESSAGE_FRAMING_TOKENS))
        .saturating_add(REQUEST_FRAMING_TOKENS)
}

/// The most bytes an argument of type `ty` takes in its JSON form, when
/// something bounds it.
fn placed_bytes(ty: &TypeRef, refinement: Option<&Refinement>) -> Option<u64> {
    // An image's place in the text holds only its stand-in; the picture's
    // own tokens are counted at its model's ceiling. A list of images with
    // no most is told of where they are counted.
    match images_held(ty, refinement) {
        HeldImages::AtMost { text_bytes, .. } => return Some(text_bytes),
        HeldImages::Unbounded => return Some(0),
        HeldImages::None => {}
    }
    match ty {
        TypeRef::Named { name, .. } => match name.name.as_str() {
            // Only a length range bounds a text's size; a calc says
            // nothing about how long a value it accepts may be.
            "String" => refinement
                .and_then(Refinement::length_bounds)
                .map(|(_, max)| max.saturating_mul(STRING_JSON_BYTES_PER_CHAR).saturating_add(STRING_JSON_QUOTES)),
            "Int" => Some(INT_JSON_BYTES),
            "Float" => Some(FLOAT_JSON_BYTES),
            "Bool" => Some(BOOL_JSON_BYTES),
            _ => None,
        },
        TypeRef::Generic { name, args, .. } if name.name == "Option" && args.len() == 1 => {
            placed_bytes(&args[0], refinement).map(|inner| inner.max(NULL_JSON_BYTES))
        }
        _ => None,
    }
}

fn unplaceable(prompt: &str, param: &str, ty: &TypeRef) -> UnknownReason {
    let message = match ty {
        TypeRef::Named { name, .. } if name.name == "String" => format!(
            "Prompt {prompt} places the argument {param} with no maximum length; declare one with `where len_between(1, N)`."
        ),
        _ => format!("Prompt {prompt} places the argument {param}, a {} with no maximum length.", ty.source_text()),
    };
    UnknownReason::new(UnknownKind::NoMaxLength, prompt, message)
}

fn is_history(ty: &TypeRef) -> bool {
    matches!(ty, TypeRef::Generic { name, args, .. }
        if name.name == "List" && matches!(args.as_slice(), [TypeRef::Named { name, .. }] if name.name == "AiMessage"))
}

/// The pictures a parameter sends: the most, with the most bytes that
/// stand for them in the text (`PromptImage::argument_in_text`).
enum HeldImages {
    None,
    AtMost { images: u64, text_bytes: u64 },
    /// A list whose length nothing bounds.
    Unbounded,
}

/// The pictures a parameter of type `ty` sends. It is `corvid_ir::sent_as`,
/// which the engines ask, read from the type as it is written.
fn images_held(ty: &TypeRef, refinement: Option<&Refinement>) -> HeldImages {
    use corvid_ast::prompt_template::{IMAGE_IN_TEXT, IMAGE_SEPARATOR};
    match ty {
        TypeRef::Named { name, .. } | TypeRef::Qualified { name, .. } if name.name == "PromptImage" => {
            HeldImages::AtMost { images: 1, text_bytes: IMAGE_IN_TEXT.len() as u64 }
        }
        TypeRef::Generic { name, args, .. } if args.len() == 1 => match (name.name.as_str(), &args[0]) {
            ("Grounded" | "Tainted" | "Uncertain", inner) => images_held(inner, refinement),
            ("Option", inner) => match images_held(inner, refinement) {
                HeldImages::AtMost { images, text_bytes } => HeldImages::AtMost { images, text_bytes: text_bytes.max(NULL_JSON_BYTES) },
                other => other,
            },
            ("List", item) => match (images_held(item, None), refinement.and_then(Refinement::length_bounds)) {
                (HeldImages::None, _) => HeldImages::None,
                (HeldImages::AtMost { images, text_bytes }, Some((_, most))) => HeldImages::AtMost {
                    images: images.saturating_mul(most),
                    text_bytes: text_bytes
                        .saturating_add(IMAGE_SEPARATOR.len() as u64)
                        .saturating_mul(most)
                        .max("[]".len() as u64),
                },
                _ => HeldImages::Unbounded,
            },
            _ => HeldImages::None,
        },
        _ => HeldImages::None,
    }
}

/// A model's price, as whoever prices the tree knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelPrice {
    Priced { input_per_million: Decimal, output_per_million: Decimal },
    /// Its provider bills nothing (a local model): a known $0.
    Free,
    Unpriced,
}

/// What pricing a cost tree needs beyond the compiler's bounds.
pub trait Pricing {
    fn price(&self, model: &str) -> ModelPrice;
    /// What a call through `model`'s batch API costs (batch requests BR-3).
    /// Without batch prices it is the ordinary price, which can only
    /// over-count.
    fn batch_price(&self, model: &str) -> ModelPrice {
        self.price(model)
    }
    /// The model a prompt that names none runs on, when it is known.
    fn default_model(&self) -> Option<String>;
    /// The models a call to `model` can move to when it fails, as the
    /// deployment's configuration says (`fall_back_to`). Only the model that
    /// answers is charged, so a call costs at most the dearest of `model`
    /// and these.
    fn fallbacks(&self, _model: &str) -> Vec<String> {
        Vec::new()
    }
    /// Why the configuration that prices a call could not be read, when it
    /// could not: every bound is then unknown.
    fn unreadable(&self) -> Option<String> {
        None
    }
    /// The tokens of the reply schema `prompt` sends, when it asks for a
    /// structured reply; `None` when the schema was not measured, which
    /// leaves the bound unknown rather than counting it as nothing.
    fn reply_schema_tokens(&self, prompt: &str) -> Option<u64>;
    /// The most tokens `model` counts for one image: its provider's
    /// published ceiling (`corvid_ast::image_token_ceiling`). `None` when
    /// none is published, which leaves the bound of a call that sends an
    /// image to it unknown rather than counting the image as nothing.
    fn image_tokens(&self, model: &str) -> Option<u64>;
}

/// The bound of a cost tree's model calls: an exact upper bound, or why
/// there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostBound {
    Known(Decimal),
    Unknown(Vec<UnknownReason>),
}

impl CostBound {
    fn zero() -> Self {
        Self::Known(Decimal::ZERO)
    }

    /// Both bounds together: the sum when both are known, else every reason.
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Known(a), Self::Known(b)) => Self::Known(amount::add(a, b)),
            (a, b) => Self::Unknown([a.reasons(), b.reasons()].concat()),
        }
    }

    /// The dearer of two alternatives.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Known(a), Self::Known(b)) => Self::Known(a.max(b)),
            (a, b) => Self::Unknown([a.reasons(), b.reasons()].concat()),
        }
    }

    fn times(self, n: u64) -> Self {
        match self {
            Self::Known(a) => Self::Known(amount::times(a, n)),
            unknown => unknown,
        }
    }

    fn reasons(self) -> Vec<UnknownReason> {
        match self {
            Self::Known(_) => Vec::new(),
            Self::Unknown(reasons) => reasons,
        }
    }

    /// Repeated reasons removed, the first of each kept, in order.
    fn deduplicated(self) -> Self {
        match self {
            Self::Unknown(reasons) => {
                let mut seen = std::collections::HashSet::new();
                Self::Unknown(
                    reasons
                        .into_iter()
                        .filter(|reason| seen.insert((reason.kind, reason.subject.clone(), reason.message.clone())))
                        .collect(),
                )
            }
            known => known,
        }
    }
}

/// The part of a cost tree that pricing reads, and nothing else: what a
/// server that prices a contract when it starts needs from the compiler. A
/// built program carries it, because the full tree holds source spans and
/// names it cannot read back. [`cost_bound`] prices a plan, so there is one
/// pricing walk for an estimate and for a plan read back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CostPlan {
    pub tree: PlanStep,
    /// Whether the estimate has a bound at all.
    pub bounded: bool,
}

/// One step of a [`CostPlan`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlanStep {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub kind: PlanKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_calls: Option<PromptCalls>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<PlanStep>,
}

/// How a [`PlanStep`] combines its children, and what a tool step costs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanKind {
    /// Takes its dearer side.
    Branch,
    /// Multiplies, or is unknown with no count.
    Loop { iterations: Option<u64> },
    /// Costs what its effects declare, when it calls nothing further.
    Tool {
        #[serde(with = "corvid_decimal::json_text")]
        cost: Decimal,
    },
    /// Adds its children.
    Other,
}

impl CostPlan {
    /// The plan of `estimate`. Every field of the tree is named here, so a
    /// field or step kind added later must be decided on here, never
    /// silently left out of the price.
    pub fn of(estimate: &super::CostEstimate) -> Self {
        let super::CostEstimate { dimensions: _, tree, warnings: _, bounded } = estimate;
        Self { tree: PlanStep::of(tree), bounded: *bounded }
    }
}

impl PlanStep {
    fn of(node: &super::CostTreeNode) -> Self {
        // A step's span, and whether its tool is dangerous, do not change
        // what it can cost.
        let super::CostTreeNode { name, kind, costs, children, span: _, dangerous: _, file, model_calls } = node;
        let kind = match kind {
            super::CostNodeKind::Branch => PlanKind::Branch,
            super::CostNodeKind::Loop { iterations } => PlanKind::Loop { iterations: *iterations },
            super::CostNodeKind::Tool => PlanKind::Tool { cost: costs.get("cost").copied().unwrap_or(Decimal::ZERO) },
            super::CostNodeKind::Agent
            | super::CostNodeKind::Prompt
            | super::CostNodeKind::Sequence
            | super::CostNodeKind::Condition
            | super::CostNodeKind::Approval
            | super::CostNodeKind::Table { operation: _ } => PlanKind::Other,
        };
        Self {
            name: name.clone(),
            file: file.clone(),
            kind,
            model_calls: model_calls.clone(),
            children: children.iter().map(PlanStep::of).collect(),
        }
    }
}

/// The bound of `estimate`'s model calls under `pricing`: [`plan_bound`]
/// of its [`CostPlan`].
pub fn cost_bound(estimate: &super::CostEstimate, pricing: &dyn Pricing) -> CostBound {
    plan_bound(&CostPlan::of(estimate), pricing)
}

/// The bound of `plan`'s model calls under `pricing`, worst case as
/// `@budget` takes it: a sequence adds, a branch takes its dearer side, a
/// bounded loop multiplies, and an unbounded loop, recursion or a module
/// not loaded is unknown. A plan with no bound is never reported known,
/// even if its tree names no cause.
pub fn plan_bound(plan: &CostPlan, pricing: &dyn Pricing) -> CostBound {
    match bound_of(&plan.tree, pricing, None).deduplicated() {
        CostBound::Known(_) if !plan.bounded => CostBound::Unknown(vec![UnknownReason::new(
            UnknownKind::Unbounded,
            &plan.tree.name,
            format!("What {} can cost has no bound.", plan.tree.name),
        )]),
        bound => bound,
    }
}

fn bound_of(node: &PlanStep, pricing: &dyn Pricing, file: Option<&str>) -> CostBound {
    let file = node.file.as_deref().or(file);
    let children = || node.children.iter().map(|child| bound_of(child, pricing, file));
    let own = match (&node.model_calls, &node.kind) {
        (Some(calls), _) => prompt_bound(&node.name, calls, pricing, file),
        // A tool or connector step costs what its effects declare (`cost:
        // $1.00` for a card charge or a paid API): real money the action can
        // spend, as `@budget` counts it. A prompt's own declared cost is an
        // estimate its model's prices replace, so it is not added.
        (None, PlanKind::Tool { cost }) if node.children.is_empty() => CostBound::Known((*cost).max(Decimal::ZERO)),
        (None, _) => CostBound::zero(),
    };
    match &node.kind {
        PlanKind::Branch => own.and(children().reduce(CostBound::or).unwrap_or_else(CostBound::zero)),
        PlanKind::Loop { iterations: Some(n) } => own.and(children().fold(CostBound::zero(), CostBound::and).times(*n)),
        PlanKind::Loop { iterations: None } => {
            let subject = qualified(file, &node.name);
            CostBound::Unknown(vec![UnknownReason {
                kind: UnknownKind::UnboundedLoop,
                message: format!("A loop in {subject} runs a number of times nothing bounds."),
                subject,
            }])
            .and(children().fold(CostBound::zero(), CostBound::and))
        }
        _ => own.and(children().fold(CostBound::zero(), CostBound::and)),
    }
}

fn prompt_bound(prompt: &str, calls: &PromptCalls, pricing: &dyn Pricing, file: Option<&str>) -> CostBound {
    let mut reasons: Vec<UnknownReason> = calls
        .unknown
        .iter()
        .map(|reason| UnknownReason { subject: qualified(file, &reason.subject), ..reason.clone() })
        .collect();
    let subject = qualified(file, prompt);
    let mut total = Decimal::ZERO;
    if let Some(why) = pricing.unreadable().filter(|_| !calls.calls.is_empty()) {
        reasons.push(UnknownReason {
            kind: UnknownKind::ConfigurationUnreadable,
            subject: "corvid.toml".to_string(),
            message: format!("What the models charge is not known, because their configuration cannot be read: {why}."),
        });
    }
    for call in &calls.calls {
        let models: Vec<String> = match &call.model {
            CallModel::Named(model) => vec![model.clone()],
            CallModel::DearestOf(models) => models.clone(),
            CallModel::DeploymentDefault => match pricing.default_model() {
                Some(model) => vec![model],
                None => {
                    reasons.push(UnknownReason {
                        kind: UnknownKind::ModelChosenAtRunTime,
                        subject: subject.clone(),
                        message: format!("Prompt {subject} names no model, so it runs on the deployment's default, which is not known here."),
                    });
                    continue;
                }
            },
        };
        let schema = if call.structured_reply { pricing.reply_schema_tokens(prompt) } else { Some(0) };
        let Some(schema) = schema else {
            reasons.push(UnknownReason {
                kind: UnknownKind::ReplySchemaNotMeasured,
                subject: subject.clone(),
                message: format!("Prompt {subject} asks for a structured reply whose schema was not measured here."),
            });
            continue;
        };
        let input = call.input_tokens.saturating_add(schema);
        let mut dearest = Decimal::ZERO;
        // Each model that can answer, with the model the call was sent to,
        // whose limit the request keeps when it moves. A `with batch` call
        // never moves.
        let answering = models.iter().flat_map(|sent_to| {
            let moves = if call.batch { Vec::new() } else { pricing.fallbacks(sent_to) };
            std::iter::once((sent_to.clone(), sent_to)).chain(moves.into_iter().map(move |model| (model, sent_to)))
        });
        for (model, sent_to) in answering {
            let model = &model;
            let price = if call.batch { pricing.batch_price(model) } else { pricing.price(model) };
            match price {
                ModelPrice::Free => {}
                ModelPrice::Unpriced => reasons.push(UnknownReason {
                    kind: UnknownKind::UnpricedModel,
                    subject: model.clone(),
                    message: if model == sent_to {
                        format!("Model {model} has no price, so a call to it costs an unknown amount.")
                    } else {
                        format!("Model {model} has no price, and a failed call to {sent_to} moves to it (`fall_back_to`), so the call costs an unknown amount.")
                    },
                }),
                ModelPrice::Priced { input_per_million, output_per_million } => {
                    // Each image at this model's ceiling, or no bound for it.
                    let input = if call.images == 0 {
                        input
                    } else {
                        match pricing.image_tokens(model) {
                            Some(per_image) => input.saturating_add(call.images.saturating_mul(per_image)),
                            None => {
                                reasons.push(UnknownReason {
                                    kind: UnknownKind::ImageInput,
                                    subject: subject.clone(),
                                    message: format!(
                                        "Prompt {subject} sends an image to model {model}, and no provider publishes the most tokens one image can take on that model, so the image's cost has no bound. A model declared with `provider: openai` or `provider: anthropic` and a `name:` that provider lists makes it known; stating a model's own count (`image_tokens:`) is not built yet."
                                    ),
                                });
                                continue;
                            }
                        }
                    };
                    dearest = dearest.max(call_cost(input, call.output_tokens_of(sent_to), input_per_million, output_per_million));
                }
            }
        }
        total = amount::add(total, amount::times(dearest, call.times));
    }
    if reasons.is_empty() { CostBound::Known(total) } else { CostBound::Unknown(reasons) }
}

/// Tokens at a per-million price, exactly: the point moved six places, as
/// the runtime prices a call (`CallPrices::cost`). Only an amount past 28
/// decimal places is rounded, and up, so the bound is never below the cost.
fn call_cost(input: u64, output: u64, input_per_million: Decimal, output_per_million: Decimal) -> Decimal {
    let per = |tokens: u64, rate: Decimal| {
        let scaled = amount::times(rate, tokens);
        match Decimal::from_parts(scaled.coefficient(), scaled.scale() + 6) {
            Ok(exact) => exact,
            Err(corvid_decimal::DecimalError::TooManyFractionalDigits { .. }) => scaled
                .divide(&Decimal::from_int(1_000_000), i64::from(corvid_decimal::MAX_SCALE), corvid_decimal::RoundingMode::Ceiling)
                .unwrap_or_else(|_| amount::largest()),
            Err(_) => amount::largest(),
        }
    };
    amount::add(per(input, input_per_million), per(output, output_per_million))
}

fn qualified(file: Option<&str>, name: &str) -> String {
    match file {
        Some(path) => format!("{path}::{name}"),
        None => name.to_string(),
    }
}
