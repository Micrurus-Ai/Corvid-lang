use super::*;

/// The runtime's calls a built-in field rule makes
/// (`corvid_runtime::ffi_bridge::refinement_hold`, `decimal` and
/// `rule_to_ask`): the handlers that stop on a value outside its rule, in
/// a library the ones that may hold the failure for the host instead
/// (library failures LF-3c), the exact compares of a `Decimal`, and the
/// naming of the field before the stop. Every argument and answer is a
/// 64-bit word; `place` is where the value is written, a `StopPlace`
/// record or 0 (`emit_stop_place`).
pub(in crate::lowering) struct RefinementFuncs {
    /// `corvid_refinement_violated_int(prefix, value, suffix, place)`: an `Int`
    /// outside its `between` bounds.
    pub violated_int: FuncId,
    /// `corvid_refinement_violated_text(prefix, value, suffix, place)`: a `String`
    /// outside its `len_between` bounds, or blank under `not_blank`.
    pub violated_text: FuncId,
    /// `corvid_refinement_violated_decimal(prefix, value, suffix, place)`: a
    /// `Decimal`, shown as its exact text, unquoted.
    pub violated_decimal: FuncId,
    /// The same three, holding the failure when the code tests the slot
    /// after the construction.
    pub hold_int: FuncId,
    pub hold_text: FuncId,
    pub hold_decimal: FuncId,
    /// `corvid_decimal_outside(value, min, max) -> Int`: 1 when a
    /// `Decimal` is outside its bounds, by the interpreter's rule
    /// (`Refinement::admits_decimal`).
    pub decimal_outside: FuncId,
    /// `corvid_decimal_breaks_places(value, places, ranged, min, max) -> Int`.
    pub decimal_breaks_places: FuncId,
    /// `corvid_rule_breached_at(slot)`: names the field whose rule a value
    /// breaks, before the stop, for a server's log.
    pub breached_at: FuncId,
}

pub(in crate::lowering) fn declare_refinement_funcs(module: &mut ObjectModule) -> Result<RefinementFuncs, CodegenError> {
    let mut declare = |name: &str, params: usize, returns: bool| {
        let mut sig = module.make_signature();
        for _ in 0..params {
            sig.params.push(AbiParam::new(I64));
        }
        if returns {
            sig.returns.push(AbiParam::new(I64));
        }
        module
            .declare_function(name, Linkage::Import, &sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {name}: {e}"), Span::new(0, 0)))
    };
    Ok(RefinementFuncs {
        violated_int: declare("corvid_refinement_violated_int", 4, false)?,
        violated_text: declare("corvid_refinement_violated_text", 4, false)?,
        violated_decimal: declare("corvid_refinement_violated_decimal", 4, false)?,
        hold_int: declare("corvid_refinement_hold_int", 4, false)?,
        hold_text: declare("corvid_refinement_hold_text", 4, false)?,
        hold_decimal: declare("corvid_refinement_hold_decimal", 4, false)?,
        decimal_outside: declare("corvid_decimal_outside", 3, true)?,
        decimal_breaks_places: declare("corvid_decimal_breaks_places", 5, true)?,
        breached_at: declare("corvid_rule_breached_at", 1, false)?,
    })
}
