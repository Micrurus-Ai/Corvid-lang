use super::*;
use corvid_ast::{DimensionValue, EffectDecl};

impl<'a> Checker<'a> {
    pub(super) fn check_effect_decl_confidence(&mut self, effect: &EffectDecl) {
        for dim in &effect.dimensions {
            match (&dim.name.name[..], &dim.value) {
                ("confidence", DimensionValue::Number(value)) if !(0.0..=1.0).contains(value) => {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::InvalidConfidence { value: *value },
                        dim.span,
                        "confidence.min_threshold",
                    ));
                }
                ("trust", DimensionValue::ConfidenceGated { threshold, .. })
                    if !(0.0..=1.0).contains(threshold) =>
                {
                    self.errors.push(TypeError::with_guarantee(
                        TypeErrorKind::InvalidConfidence { value: *threshold },
                        dim.span,
                        "confidence.min_threshold",
                    ));
                }
                _ => {}
            }
        }
    }

    /// An effect that cannot be undone says who may perform it
    /// (docs/proposals/an-irreversible-effect-says-who-decides.md). Warned
    /// at the declaration, used or not, since the next tool to use it is
    /// not written yet: a warning for the period docs/stability.md gives,
    /// then an error.
    pub(super) fn check_irreversible_effect_says_who_decides(&mut self, effect: &EffectDecl) {
        if crate::effects::irreversible_effect_leaves_trust_unsaid(effect) {
            self.warnings.push(TypeWarning::new(
                TypeWarningKind::IrreversibleEffectWithoutTrust { effect: effect.name.name.clone() },
                effect.name.span,
            ));
        }
    }
}
