//! The bound of an agent's model calls (model prices MP-4a): known only
//! when every prompt it reaches is bounded and priced, and otherwise
//! unknown, with each reason.

use super::checked_with_file;
use crate::effects::{cost_bound, CostBound, ModelPrice, Pricing, UnknownKind};
use corvid_decimal::Decimal;

struct Prices {
    default_model: Option<&'static str>,
    schema_tokens: u64,
}

impl Pricing for Prices {
    fn price(&self, model: &str) -> ModelPrice {
        let usd = |text: &str| Decimal::parse(text).unwrap();
        match model {
            // $1 a million in, $5 a million out.
            "haiku" => ModelPrice::Priced { input_per_million: usd("1"), output_per_million: usd("5") },
            "sonnet" => ModelPrice::Priced { input_per_million: usd("3"), output_per_million: usd("15") },
            "local" => ModelPrice::Free,
            _ => ModelPrice::Unpriced,
        }
    }

    fn default_model(&self) -> Option<String> {
        self.default_model.map(str::to_string)
    }

    fn reply_schema_tokens(&self, _prompt: &str) -> Option<u64> {
        Some(self.schema_tokens)
    }

    fn image_tokens(&self, model: &str) -> Option<u64> {
        // Claude's standard tier for `haiku`; no ceiling for the others.
        (model == "haiku").then_some(1_568)
    }
}

const PRICED: Prices = Prices { default_model: Some("haiku"), schema_tokens: 0 };

fn bound(src: &str, agent: &str, pricing: &Prices) -> CostBound {
    let (file, resolved, checked) = checked_with_file(src);
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
    let effects: Vec<_> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            corvid_ast::Decl::Effect(effect) => Some(effect.clone()),
            _ => None,
        })
        .collect();
    let registry = crate::effects::EffectRegistry::from_decls(&effects);
    let estimate = crate::effects::compute_worst_case_cost(&file, &resolved, &registry, agent).expect("the agent");
    cost_bound(&estimate, pricing)
}

fn known(bound: CostBound) -> Decimal {
    match bound {
        CostBound::Known(amount) => amount,
        CostBound::Unknown(reasons) => panic!("expected a known bound, got {reasons:#?}"),
    }
}

fn kinds(bound: CostBound) -> Vec<(UnknownKind, String)> {
    match bound {
        CostBound::Unknown(reasons) => reasons.into_iter().map(|reason| (reason.kind, reason.subject)).collect(),
        CostBound::Known(amount) => panic!("expected an unknown bound, got {amount}"),
    }
}

const SUMMARIZE: &str = "prompt summarize(text: String where len_between(1, 100)) -> String:\n    with max_tokens 200\n    \"Summarize: {text}\"\n\n";

/// One call: input is the fixed text, the argument at 6 bytes a character
/// plus its quotes, and the framing; output is `max_tokens`.
#[test]
fn a_bounded_prompt_on_a_priced_model_has_an_exact_upper_bound() {
    let src = format!("{SUMMARIZE}agent main(text: String where len_between(1, 100)) -> String:\n    return summarize(text)\n");
    let input = "Summarize: ".len() as u64 + 100 * 6 + 2 + 16 + 64;
    let expected = Decimal::from_int(input as i64)
        .checked_add(&Decimal::from_int(200 * 5))
        .unwrap()
        .checked_mul(&Decimal::parse("0.000001").unwrap())
        .unwrap();
    assert_eq!(known(bound(&src, "main", &PRICED)), expected);
}

/// Three calls in sequence are three times one; a branch takes its dearer
/// side; a bounded loop multiplies.
#[test]
fn the_worst_case_adds_takes_the_dearer_branch_and_multiplies_loops() {
    let one = {
        let src = format!("{SUMMARIZE}agent main(text: String where len_between(1, 100)) -> String:\n    return summarize(text)\n");
        known(bound(&src, "main", &PRICED))
    };
    let src = format!(
        "{SUMMARIZE}agent main(text: String where len_between(1, 100), long: Bool) -> String:\n    \
         first = summarize(text)\n    if long:\n        second = summarize(text)\n        third = summarize(text)\n    \
         for i in [1, 2, 3]:\n        again = summarize(text)\n    return first\n"
    );
    let six = one.checked_mul(&Decimal::from_int(6)).unwrap();
    assert_eq!(known(bound(&src, "main", &PRICED)), six, "1 + the dearer branch (2) + a loop of 3");
}

/// Each missing bound is a reason, with its kind and the declaration.
#[test]
fn each_missing_bound_is_a_reason_naming_its_declaration() {
    let src = "prompt draft(text: String) -> String:\n    \"Draft {text}\"\n\nagent main(text: String) -> String:\n    return draft(text)\n";
    let reasons = kinds(bound(src, "main", &PRICED));
    assert!(reasons.contains(&(UnknownKind::NoMaxTokens, "draft".into())), "{reasons:?}");
    assert!(reasons.contains(&(UnknownKind::NoMaxLength, "draft".into())), "{reasons:?}");
}

/// A prompt on the deployment's default model is unknown until the
/// deployment is known, and a billed model with no price is unknown,
/// never $0; a model that bills nothing is a known $0.
#[test]
fn models_are_priced_from_the_table_and_unknown_is_never_zero() {
    let src = format!("{SUMMARIZE}agent main(text: String where len_between(1, 100)) -> String:\n    return summarize(text)\n");
    let no_default = Prices { default_model: None, schema_tokens: 0 };
    assert_eq!(kinds(bound(&src, "main", &no_default)), vec![(UnknownKind::ModelChosenAtRunTime, "summarize".into())]);

    let unpriced = Prices { default_model: Some("mystery"), schema_tokens: 0 };
    assert_eq!(kinds(bound(&src, "main", &unpriced)), vec![(UnknownKind::UnpricedModel, "mystery".into())]);

    let free = Prices { default_model: Some("local"), schema_tokens: 0 };
    assert_eq!(known(bound(&src, "main", &free)), Decimal::ZERO);
}

/// A loop nothing bounds is unknown, and the same reason is listed once.
#[test]
fn an_unbounded_loop_is_unknown_and_reasons_are_not_repeated() {
    let src = "prompt draft(text: String) -> String:\n    \"Draft {text}\"\n\n\
               agent main(text: String, items: List<String>) -> String:\n    \
               first = draft(text)\n    second = draft(text)\n    for item in items:\n        third = draft(item)\n    return first\n";
    let reasons = kinds(bound(src, "main", &PRICED));
    assert!(reasons.iter().any(|(kind, _)| *kind == UnknownKind::UnboundedLoop), "{reasons:?}");
    let no_max_tokens = reasons.iter().filter(|(kind, _)| *kind == UnknownKind::NoMaxTokens).count();
    assert_eq!(no_max_tokens, 1, "one reason for one cause, however often it is reached: {reasons:?}");
}

/// An agent that calls itself has no bound, and says so: before, its
/// zero-cost node would have read as a known, too small bound.
#[test]
fn recursion_is_unknown_never_a_smaller_known_bound() {
    let src = format!(
        "{SUMMARIZE}agent main(text: String where len_between(1, 100), n: Int) -> String:\n    first = summarize(text)\n    if n > 0:\n        again = main(text, n - 1)\n    return first\n"
    );
    let reasons = kinds(bound(&src, "main", &PRICED));
    assert!(reasons.contains(&(UnknownKind::Recursion, "main".into())), "{reasons:?}");
}

/// A structured reply sends its schema, which the pricer counts.
#[test]
fn a_structured_reply_adds_its_schema() {
    let src = "type Verdict:\n    ok: Bool\n\nprompt judge(flag: Bool) -> Verdict:\n    with max_tokens 10\n    \"Judge {flag}\"\n\n\
               agent main(flag: Bool) -> Verdict:\n    return judge(flag)\n";
    let without = known(bound(src, "main", &PRICED));
    let with = known(bound(src, "main", &Prices { default_model: Some("haiku"), schema_tokens: 1_000_000 }));
    assert_eq!(with.checked_sub(&without).unwrap(), Decimal::from_int(1), "a million schema tokens at $1 a million");
}

/// A prompt that takes a picture, written with a local `PromptImage` so the
/// checker needs no standard library: its place in the text is `[image]`.
const LOOK: &str = "type PromptImage:\n    media_type: String\n    data_base64: String\n\nprompt look(photo: PromptImage) -> String:\n    with max_tokens 200\n    \"Describe {photo}\"\n\nagent main(photo: PromptImage) -> String:\n    return look(photo)\n";

/// An image counts at its model's ceiling: the bound is the text's, with
/// `[image]` in the picture's place, and the ceiling's tokens at the input
/// price.
#[test]
fn an_image_counts_at_its_model_s_ceiling() {
    let input = "Describe ".len() as u64 + "[image]".len() as u64 + 16 + 64 + 1_568;
    let expected = Decimal::from_int(input as i64)
        .checked_add(&Decimal::from_int(200 * 5))
        .unwrap()
        .checked_mul(&Decimal::parse("0.000001").unwrap())
        .unwrap();
    assert_eq!(known(bound(LOOK, "main", &PRICED)), expected);
}

/// A priced model with no published ceiling leaves an image's bound
/// unknown, naming the model, never counting the picture as nothing; a
/// model that bills nothing needs no ceiling.
#[test]
fn an_image_on_a_model_with_no_ceiling_is_unknown_and_never_free() {
    let sonnet = Prices { default_model: Some("sonnet"), schema_tokens: 0 };
    let reasons = match bound(LOOK, "main", &sonnet) {
        CostBound::Unknown(reasons) => reasons,
        CostBound::Known(amount) => panic!("expected an unknown bound, got {amount}"),
    };
    assert_eq!(reasons.len(), 1, "{reasons:#?}");
    assert_eq!((reasons[0].kind, reasons[0].subject.as_str()), (UnknownKind::ImageInput, "look"));
    assert!(reasons[0].message.contains("model sonnet") && reasons[0].message.contains("`image_tokens:`) is not built yet"), "{}", reasons[0].message);

    let free = Prices { default_model: Some("local"), schema_tokens: 0 };
    assert_eq!(known(bound(LOOK, "main", &free)), Decimal::ZERO);
}
