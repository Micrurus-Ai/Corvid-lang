//! Map shapes shared by native eligibility, ownership analysis and lowering.
/// Native code holds tensors (NL-1) but does not call models yet: a program
/// with a model call, a transcript or an embedding runs on the interpreter,
/// refused here by name, never degraded.
pub const NATIVE_TENSOR_REQUIREMENTS: &str = "this local model call, transcript `Segment`s and embeddings run on the interpreter; native calls of tokenizers, speech, embedding, reranking and language models are planned";

pub const NATIVE_MAP_REQUIREMENTS: &str = "native maps require String, Decimal, time, currency, locale or Bytes keys and Int, String, text-held scalar, record, List or Option values of supported types";

/// Whether native code holds a map of type `ty`: its keys are one text
/// slot (a `String`, or a value held as canonical text, which the map finds
/// by value through the type's own comparison, so `1.0` and `1.00` are one
/// `Decimal` key), and its values are of a supported kind (B3).
pub fn native_string_map(ty: &corvid_types::Type) -> bool {
    use corvid_types::Type;
    fn supported_value(ty: &Type) -> bool {
        match ty {
            // An imported record is the record it names by the time it is
            // lowered (`imported_record`).
            Type::String | Type::Int | Type::Struct(_) | Type::ImportedStruct(_) => true,
            text if crate::text_scalar::is_text_scalar(text) => true,
            Type::Option(inner) | Type::List(inner) => supported_value(inner),
            _ => false,
        }
    }
    matches!(ty, Type::Map(key, value)
        if corvid_abi::equality::EqualityLayout::of_text_slot(crate::text_scalar::scalar_of(key)).is_some()
            && supported_value(value))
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
