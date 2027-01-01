//! `items.show_each(draw)` on the interpreter
//! (docs/proposals/one-row-that-cannot-be-shown.md).
//!
//! Each item is drawn by the calc, as `map` draws it. A row whose drawing
//! stops for a fault of its own is given Corvid's mark in its place, and
//! the stop is recorded in the run's trace and the server's log by
//! `corvid_runtime::row_not_shown`, the one place both engines record it.
//! The checker has held that the calc only computes, so a row that stopped
//! changed nothing.

use super::Interpreter;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{ListValue, Value};
use corvid_ast::Span;
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_runtime::row_not_shown::{self, RowNotShown};
use corvid_types::Type;
use std::collections::HashMap;
use std::sync::Arc;

impl<'ir> Interpreter<'ir> {
    pub(super) async fn eval_show_each(
        &mut self,
        list: Value,
        mut args: Vec<Value>,
        shown_ty: &Type,
        calc: &str,
        span: Span,
    ) -> Result<Value, InterpError> {
        let Value::List(list) = list else {
            return Err(InterpError::new(InterpErrorKind::TypeMismatch { expected: "List".into(), got: list.type_name() }, span));
        };
        let draw = match args.remove(0) {
            Value::Closure(closure) => closure,
            other => {
                return Err(InterpError::new(InterpErrorKind::TypeMismatch { expected: "Function".into(), got: other.type_name() }, span))
            }
        };
        let items = list.iter_cloned();
        let of = items.len();
        let mut drawn = Vec::with_capacity(of);
        for (index, item) in items.into_iter().enumerate() {
            match self.apply_closure(&draw, vec![item], span).await {
                Ok(row) => drawn.push(row),
                Err(stop) if stop.kind.is_the_rows_own_fault() => {
                    let reason = stop.kind.to_string();
                    row_not_shown::record(self.runtime, &RowNotShown { position: index + 1, of, calc, key: None, reason: &reason });
                    drawn.push(mark(shown_ty, &self.types_by_id, span)?);
                }
                Err(stop) => return Err(stop),
            }
        }
        Ok(Value::List(ListValue::new(drawn)))
    }
}

/// Corvid's mark as the row `shown_ty`'s items are: a `View`, or a table's
/// row holding that one view.
fn mark(shown_ty: &Type, types_by_id: &HashMap<DefId, &IrType>, span: Span) -> Result<Value, InterpError> {
    let Type::List(row_ty) = shown_ty else { return Err(not_a_view(shown_ty, span)) };
    let view = |ty: &Type| {
        let declared = corvid_ir::declared_type(ty, types_by_id)?;
        Some(Value::new_struct(
            declared.id,
            declared.name.clone(),
            [("html".to_string(), Value::String(Arc::from(row_not_shown::mark_html())))],
        ))
    };
    match &**row_ty {
        Type::List(cell_ty) => view(cell_ty).map(|cell| Value::List(ListValue::new([cell]))),
        other => view(other),
    }
    .ok_or_else(|| not_a_view(shown_ty, span))
}

fn not_a_view(ty: &Type, span: Span) -> InterpError {
    InterpError::new(InterpErrorKind::Other(format!("internal: `show_each` gives `{ty:?}`, which the checker holds to views")), span)
}
