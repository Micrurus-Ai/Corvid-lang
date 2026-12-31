//! Whether one value read from request text (a form or query field, or an
//! action's parameter sent as a form field) is a value of its declared
//! type, and why not: the check `corvid serve` makes on each field as it
//! reads it (`request_text::coerce_str_to_value`), so a built server can
//! list every field whose text is not a value of its type, as serve does,
//! before the whole record is decoded.
//!
//! The text has already been made JSON by the request-text rule
//! (`field_json`); what is left is what only the type knows: a `Decimal`
//! or time value's exact text, and a choice's variant. It is read by the
//! one public JSON decoder, through a builder that builds nothing, so the
//! check allocates no native value and cannot disagree with the decode
//! that follows.
//!
//! The same check reads a whole JSON value by a plan of the program's own
//! types ([`why_json_is_not_the_plans_type`]), where native code holds a
//! value of another shape: a built job runner's argument holding a search
//! result, which native code reads as a record of its own.

#![deny(clippy::undocumented_unsafe_blocks)]

use corvid_ir::IrType;
use corvid_public_json::refused_input::Why;
use corvid_public_json::{UnknownFields, ValueBuilder};
use corvid_types::Type;
use serde_json::Value as J;

/// Builds nothing: only whether the value reads, and why not.
/// `tensors` says whether a tensor is a value here: a job's argument may
/// hold one, as the interpreter's reading of it does
/// (`corvid_vm::public_json`), while request text never carries one.
struct Unbuilt {
    tensors: bool,
}

impl ValueBuilder for Unbuilt {
    type Value = ();
    fn int(&mut self, _: i64) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn bool(&mut self, _: bool) {}
    fn nothing(&mut self) {}
    fn none(&mut self, _: &Type) {}
    fn some(&mut self, _: &Type, _: ()) {}
    fn list(&mut self, _: &Type, _: Vec<()>) {}
    fn map(&mut self, _: &Type, _: Vec<((), ())>) {}
    fn ok(&mut self, _: &Type, _: ()) {}
    fn err(&mut self, _: &Type, _: ()) {}
    fn record(&mut self, _: &IrType, _: Vec<()>) {}
    fn variant(&mut self, _: &IrType, _: usize, _: Vec<()>) {}
    fn json(&mut self, _: &J) {}
    fn text_scalar(&mut self, _: corvid_public_json::text_scalar::TextScalar) {}
    fn tensor(&mut self, _: corvid_models::TensorValue) -> Option<()> {
        self.tensors.then_some(())
    }
}

/// Why `value`, read from request text, is not a value of `ty`, a type
/// the plan at `plan` knows; `None` when it is.
///
/// # Safety
/// `plan` and `plan_len` as for `corvid_json_decode_typed`.
pub(super) unsafe fn why_text_is_not_its_type(plan: *const u8, plan_len: i64, ty: &Type, value: &J) -> Option<Why> {
    // SAFETY: the caller gives a plan as `corvid_json_decode_typed` takes.
    let plan = unsafe { super::typed_json::cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    corvid_public_json::decode(value, ty, &types_by_id, UnknownFields::Reject, &mut Unbuilt { tensors: false }).err().map(|error| error.why)
}

/// [`why_text_is_not_its_type`] for the value the plan itself reads: an
/// action's parameter.
///
/// # Safety
/// As for [`why_text_is_not_its_type`].
pub(super) unsafe fn why_text_is_not_the_plans_type(plan: *const u8, plan_len: i64, value: &J) -> Option<Why> {
    // SAFETY: the caller gives a plan as `corvid_json_decode_typed` takes,
    // and its root is a type the plan knows.
    let root = unsafe { super::typed_json::cached_plan(plan, plan_len) }.root.clone();
    // SAFETY: as above.
    unsafe { why_text_is_not_its_type(plan, plan_len, &root, value) }
}

/// Why `value` is not a value of the plan's own type, in the one public
/// JSON decoder's words with the place it refused (`at `[0]`: ...`);
/// `None` when it is. Strict about unknown fields, as every argument read
/// is. Nothing is built. It accepts what the interpreter's reading of a
/// job's argument accepts: a tensor, but not a secret or an embedding.
///
/// # Safety
/// `plan` and `plan_len` as for `corvid_json_decode_typed`.
pub(super) unsafe fn why_json_is_not_the_plans_type(plan: *const u8, plan_len: i64, value: &J) -> Option<String> {
    // SAFETY: the caller gives a plan as `corvid_json_decode_typed` takes.
    let plan = unsafe { super::typed_json::cached_plan(plan, plan_len) };
    let types_by_id = plan.types_by_id();
    corvid_public_json::decode(value, &plan.root, &types_by_id, UnknownFields::Reject, &mut Unbuilt { tensors: true }).err().map(|error| error.message().to_string())
}
