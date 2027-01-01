//! Native assignment paths and element layouts.
use crate::native_string_map;

/// Compound arithmetic on a numeric local reuses its existing binding.
pub fn native_local_compound(stmt: &corvid_ir::IrStmt) -> bool {
    use corvid_types::Type;
    matches!(stmt, corvid_ir::IrStmt::Assign { root_ty: Type::Int | Type::Float, path, op: Some(_), .. } if path.is_empty())
}

/// Native record writes can traverse a chain of fields and use numeric compound operators.
pub fn native_record_assignment(stmt: &corvid_ir::IrStmt) -> bool {
    use corvid_ir::{IrPathSeg, IrStmt};
    use corvid_types::Type;
    matches!(stmt, IrStmt::Assign { root_ty: Type::Struct(_), path, op, value, .. }
        if !path.is_empty() && path.iter().all(|part| matches!(part, IrPathSeg::Field(_)))
            && (op.is_none() || matches!(value.ty, Type::Int | Type::Float)))
}

/// Collect index expressions in evaluation order and resolve the final slot type.
pub fn native_indexed_assignment(
    stmt: &corvid_ir::IrStmt,
) -> Option<(
    corvid_resolve::LocalId,
    Vec<&corvid_ir::IrExpr>,
    &corvid_ir::IrExpr,
    &corvid_types::Type,
)> {
    use corvid_types::Type;
    let corvid_ir::IrStmt::Assign {
        local_id,
        root_ty,
        path,
        op,
        value,
        ..
    } = stmt
    else {
        return None;
    };
    if path.is_empty() {
        return None;
    }
    let mut element = root_ty;
    let mut indices = Vec::with_capacity(path.len());
    for part in path {
        let corvid_ir::IrPathSeg::Index(index) = part else {
            return None;
        };
        element = match element {
            Type::List(item) => item,
            Type::Map(_, item) if path.len() == 1 && native_string_map(root_ty) => item,
            _ => return None,
        };
        indices.push(index);
    }
    // Text is added to text; neither carries sources the slot would lose.
    let text = *element != Type::String || value.ty == Type::String;
    if op.is_some() && !matches!(element, Type::Int | Type::Float) && !(combined_by_a_call(element) && text) {
        return None;
    }
    Some((*local_id, indices, value, element))
}

/// Whether a compound operator on a list's item or a map's value of this
/// type calls the operator's runtime entry point on the value the slot
/// holds: a `Decimal`, a time value, or text.
pub(crate) fn combined_by_a_call(element: &corvid_types::Type) -> bool {
    *element == corvid_types::Type::String || crate::text_scalar::is_text_scalar(crate::text_scalar::scalar_of(element))
}

/// How native code sorts `list.sort()` on this list: by the items' equality
/// layout, for the item types the checker lets a list sort (`Int`, `Float`,
/// `String`), or `None` for any other list.
pub fn native_list_sort(receiver: &corvid_types::Type) -> Option<corvid_abi::equality::EqualityLayout> {
    use corvid_abi::equality::EqualityLayout as Layout;
    use corvid_types::Type;
    match receiver {
        Type::List(item) => match **item {
            Type::Int => Some(Layout::Int),
            Type::Float => Some(Layout::Float),
            Type::String => Some(Layout::String),
            _ => None,
        },
        _ => None,
    }
}

/// Element layouts supported by the native list append operation.
/// Whether native code runs `list.slice(start, end)` on this list: every
/// list whose element has a native slot, the same rule `append` keeps,
/// because the new list holds the same kind of slot.
pub fn native_list_slice(receiver: &corvid_types::Type) -> bool {
    match receiver {
        corvid_types::Type::List(element) => native_list_append(receiver, element),
        _ => false,
    }
}

pub fn native_list_append(receiver: &corvid_types::Type, item: &corvid_types::Type) -> bool {
    use corvid_types::Type;
    let Type::List(element) = receiver else {
        return false;
    };
    if **element == Type::Float && *item == Type::Int {
        return true;
    }
    // A grounded number is a heap value of the runtime's own type, which
    // the list's type info names for its items (GM-4c-1).
    if element.as_ref() == item && crate::grounded_scalar(item) {
        return true;
    }
    // These slots have a concrete native representation and, for heap
    // elements, a corresponding list element destructor and tracer.
    element.as_ref() == item
        && matches!(
            item,
            Type::Int
                | Type::Float
                | Type::Bool
                | Type::String
                | Type::Decimal
                | Type::Duration
                | Type::Instant
                | Type::TimeZone
                | Type::ZonedTime
                | Type::Currency
                | Type::Locale
                | Type::Bytes
                | Type::Secret
                | Type::Tensor { .. }
                | Type::Embedding(_)
                | Type::DbHandle
                | Type::JsonValue
                | Type::JsonBuilder
                | Type::Struct(_)
                | Type::ImportedStruct(_)
                | Type::List(_)
                | Type::Result(_, _)
                | Type::Option(_)
                | Type::Weak(_, _)
        )
}
