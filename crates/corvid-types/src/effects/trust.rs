//! Trust-tier approval derivation.
//!
//! The compile-time approve gate keys on the `dangerous` keyword AND
//! on the trust tier a tool's effect row composes: an effect whose
//! `trust` dimension is `supervisor_required` or `human_required`
//! derives the same approve requirement `dangerous` declares. An
//! author who declares high-trust semantics but forgets the
//! `dangerous` marker still gets compile-time protection — the
//! silent-footgun shape (declared high trust, zero enforcement) is
//! exactly what the language exists to prevent.
//!
//! Scope: TOOL call sites. Prompts and agents with high-trust
//! effects interact with the `@trust` ceiling and runtime
//! escalation instead — an LLM render is not an action; a tool call
//! is.

use super::EffectRegistry;
use corvid_ast::DimensionValue;

/// The two trust tiers that derive an approve requirement at tool
/// call sites. `autonomous` (and the confidence-gated
/// `autonomous_if_confident(...)`, which typechecks as `autonomous`
/// and escalates at runtime) do not.
const APPROVAL_DERIVING_TIERS: &[&str] = &["supervisor_required", "human_required"];

/// If this effect row derives an approve requirement from its trust
/// tier, return the `(effect_name, tier)` pair that drives it — the
/// diagnostic must name both so the author can see exactly which
/// declaration created the obligation.
/// Whether the effect named `effect` has a trust tier that requires an
/// approval, in `registry`. The by-name form of
/// [`effect_row_trust_requires_approval`], for a caller that holds an
/// effect's name and the registry of the module declaring it.
pub fn effect_requires_approval(effect: &str, registry: &EffectRegistry) -> bool {
    registry.get(effect).is_some_and(|profile| {
        matches!(profile.dimensions.get("trust"), Some(DimensionValue::Name(tier)) if APPROVAL_DERIVING_TIERS.contains(&tier.as_str()))
    })
}

/// Whether a declared effect says it cannot be undone (`reversible: false`)
/// and leaves unsaid who may perform it (no `trust:`).
///
/// "Cannot be undone" is the consequence; who may cause it (a person, a
/// supervisor, or nobody asked) has more than one reasonable answer, so the
/// declaration says it (docs/proposals/an-irreversible-effect-says-who-decides.md).
/// Any written trust counts, `autonomous_if_confident(...)` included: the
/// author chose. `corvid check` and `corvid build` both run the checker
/// that applies it.
pub fn irreversible_effect_leaves_trust_unsaid(effect: &corvid_ast::EffectDecl) -> bool {
    let named = |name: &'static str| {
        effect
            .dimensions
            .iter()
            .filter(move |dim| super::canonical_dimension_name(&dim.name.name) == name)
    };
    let irreversible = named("reversible").any(|dim| dim.value == DimensionValue::Bool(false));
    irreversible && named("trust").next().is_none()
}

pub fn effect_row_trust_requires_approval(
    effect_row: &corvid_ast::EffectRow,
    registry: &EffectRegistry,
) -> Option<(String, String)> {
    effect_row.effects.iter().find_map(|eff| {
        let profile = registry.get(&eff.name.name)?;
        match profile.dimensions.get("trust") {
            Some(DimensionValue::Name(tier)) if APPROVAL_DERIVING_TIERS.contains(&tier.as_str()) => {
                Some((eff.name.name.clone(), tier.clone()))
            }
            _ => None,
        }
    })
}
