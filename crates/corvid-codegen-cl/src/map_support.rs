//! Map shapes shared by native eligibility, ownership analysis and lowering.
/// Native code holds tensors (NL-1) but does not call models yet: a program
/// with a model call, a transcript or an embedding runs on the interpreter,
/// refused here by name, never degraded.
pub const NATIVE_TENSOR_REQUIREMENTS: &str = "this local model call, transcript `Segment`s and embeddings run on the interpreter; native calls of tokenizers, speech, embedding, reranking and language models are planned";

/// Whether native code holds a map of type `ty`: its keys are ones
/// [`map_key_layout`] holds, and its values are of a supported kind.
pub fn native_string_map(ty: &corvid_types::Type) -> bool {
    matches!(ty, corvid_types::Type::Map(key, value) if held_key(key) && held_value(value))
}

fn held_key(ty: &corvid_types::Type) -> bool {
    map_key_layout(ty).is_some()
}

/// How a native map holds and compares a key of type `ty`
/// ([`corvid_abi::equality::EqualityLayout::of_map_key`]), or `None` when
/// it holds no such key.
pub fn map_key_layout(ty: &corvid_types::Type) -> Option<corvid_abi::equality::EqualityLayout> {
    corvid_abi::equality::EqualityLayout::of_map_key(crate::text_scalar::scalar_of(ty))
}

fn held_value(ty: &corvid_types::Type) -> bool {
    use corvid_types::Type;
    match ty {
        // An imported record is the record it names by the time it is
        // lowered (`imported_record`).
        Type::String | Type::Int | Type::Struct(_) | Type::ImportedStruct(_) => true,
        text if crate::text_scalar::is_text_scalar(text) => true,
        Type::Option(inner) | Type::List(inner) => held_value(inner),
        _ => false,
    }
}

/// Why native code does not hold the map `ty`, in the words a program is
/// written in: the map's type, whether its keys or its values are the part
/// not held, and the kinds that are. `name` names a type as the program
/// writes it. The kinds listed are read from the same rules
/// [`native_string_map`] applies, so the message cannot drift from them.
pub fn native_map_refusal(ty: &corvid_types::Type, name: &dyn Fn(&corvid_types::Type) -> String) -> String {
    use corvid_types::Type;
    let plain = [
        Type::String, Type::Int, Type::Bool, Type::Float, Type::Decimal, Type::Duration, Type::Instant,
        Type::TimeZone, Type::ZonedTime, Type::Currency, Type::Locale, Type::Bytes,
    ];
    let listed = |held: fn(&Type) -> bool| -> Vec<String> {
        plain.iter().filter(|ty| held(ty)).map(|ty| format!("`{}`", ty.display_name())).collect()
    };
    let either = |names: Vec<String>| match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    };
    let Type::Map(key, value) = ty else {
        return format!("a built program does not hold a `{}`", name(ty));
    };
    let (part, kinds) = if !held_key(key) {
        (format!("has `{}` keys", name(key)), format!("a built program's map keys are {}", either(listed(held_key))))
    } else {
        let mut kinds = listed(held_value);
        kinds.push("a record".to_string());
        (format!("has `{}` values", name(value)), format!("a built program's map values are {}, or a `List` or `Option` of one", either(kinds)))
    };
    format!("a `{}` {part}, and {kinds}", name(ty))
}

#[cfg(test)]
mod refusal_tests {
    use super::native_map_refusal;
    use corvid_types::Type;

    fn said(ty: &Type) -> String {
        native_map_refusal(ty, &|ty| ty.display_name())
    }

    #[test]
    fn a_refusal_names_the_map_the_part_not_held_and_what_is_held() {
        let by_float = Type::Map(Box::new(Type::Float), Box::new(Type::Int));
        assert_eq!(
            said(&by_float),
            "a `Map<Float, Int>` has `Float` keys, and a built program's map keys are `String`, `Int`, `Bool`, `Decimal`, `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale` or `Bytes`"
        );
        let of_floats = Type::Map(Box::new(Type::String), Box::new(Type::Float));
        assert_eq!(
            said(&of_floats),
            "a `Map<String, Float>` has `Float` values, and a built program's map values are `String`, `Int`, `Decimal`, `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale`, `Bytes` or a record, or a `List` or `Option` of one"
        );
    }
}

/// A read out of a map whose answer is grounded (native grounded option
/// GO-3): `counts["owl"]` on a grounded map, or on a plain map by a
/// grounded key. The answer is a grounded `Option` carrying the map's
/// sources, then the key's. Answers the map and the key when native code
/// runs the read: a map it holds, with `String` keys.
pub fn grounded_map_read(expr: &corvid_ir::IrExpr) -> Option<(&corvid_ir::IrExpr, &corvid_ir::IrExpr)> {
    use corvid_types::Type;
    let corvid_ir::IrExprKind::Index { target, index } = &expr.kind else { return None };
    let plain = |ty: &'_ Type| -> Type {
        match ty {
            Type::Grounded(inner) => (**inner).clone(),
            other => other.clone(),
        }
    };
    let grounded = matches!(target.ty, Type::Grounded(_)) || matches!(index.ty, Type::Grounded(_));
    let map = plain(&target.ty);
    let string_keys = matches!(&map, Type::Map(key, _) if **key == Type::String);
    (grounded && crate::grounded_option(&expr.ty) && string_keys && native_string_map(&map) && plain(&index.ty) == Type::String)
        .then_some((target.as_ref(), index.as_ref()))
}

/// `map.remove(key)` on a map native code holds: the map and the key.
pub fn native_map_remove(expr: &corvid_ir::IrExpr) -> Option<(&corvid_ir::IrExpr, &corvid_ir::IrExpr)> {
    let corvid_ir::IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::MapRemove, receiver, args } = &expr.kind else {
        return None;
    };
    let [key] = args.as_slice() else { return None };
    native_string_map(&receiver.ty).then_some((receiver.as_ref(), key))
}

pub fn native_string_map_lookup(
    expr: &corvid_ir::IrExpr,
) -> Option<(&corvid_ir::IrExpr, &corvid_ir::IrExpr)> {
    use corvid_ir::IrExprKind;
    let (receiver, key) = match &expr.kind {
        IrExprKind::Index { target, index } => (target.as_ref(), index.as_ref()),
        IrExprKind::BuiltinMethod {
            kind:
                corvid_types::BuiltinMethodKind::MapGet
                | corvid_types::BuiltinMethodKind::MapContainsKey,
            receiver,
            args,
        } => {
            let [key] = args.as_slice() else { return None };
            (receiver.as_ref(), key)
        }
        _ => return None,
    };
    native_string_map(&receiver.ty).then_some((receiver, key))
}
