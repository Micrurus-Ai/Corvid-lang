use super::*;

/// The runtime's form calls a built program makes
/// (`corvid_runtime::ffi_bridge::form_exports`): `form_for`, `button_for`,
/// `address_for` and the fields a page script reads. Every argument and
/// answer is a 64-bit word: a String, a plan's address or length, or a
/// count.
pub(in crate::lowering) struct FormFuncs {
    /// `corvid_form_route(target, label, json, plan, plan_len, number) -> String`
    pub route: FuncId,
    /// `corvid_form_action(path, label, json, plan, plan_len, number) -> String`
    pub action: FuncId,
    /// `corvid_form_blank(target, label, for_action, plan, plan_len, number) -> String`
    ///
    /// `number` is the form's own (`corvid_ir::form_number`), 0 for none.
    pub blank: FuncId,
    /// `corvid_form_button(path, label, field, json, plan, plan_len) -> String`
    pub button: FuncId,
    /// `corvid_route_address(target, values, plans, plan_lens, count) -> String`
    pub address: FuncId,
    /// `corvid_browser_fields(json, plan, plan_len, map_plan, map_plan_len,
    /// map_typeinfos) -> Map<String, List<String>>`
    pub browser_fields: FuncId,
}

pub(in crate::lowering) fn declare_form_funcs(module: &mut ObjectModule) -> Result<FormFuncs, CodegenError> {
    let mut declare = |name: &str, params: usize| {
        let mut sig = module.make_signature();
        for _ in 0..params {
            sig.params.push(AbiParam::new(I64));
        }
        sig.returns.push(AbiParam::new(I64));
        module
            .declare_function(name, Linkage::Import, &sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {name}: {e}"), Span::new(0, 0)))
    };
    Ok(FormFuncs {
        route: declare("corvid_form_route", 6)?,
        action: declare("corvid_form_action", 6)?,
        blank: declare("corvid_form_blank", 6)?,
        button: declare("corvid_form_button", 6)?,
        address: declare("corvid_route_address", 5)?,
        browser_fields: declare("corvid_browser_fields", 6)?,
    })
}
