//! Writing a checked type back as source, for the REPL.
//!
//! The REPL compiles each turn as a file, and a local from an earlier
//! turn reaches the next one as a parameter of the turn's agent, so its
//! type must be written out the way a person would declare it.

use crate::types::{ImportedStructType, Type};
use corvid_ast::{Ident, Span, TypeRef};
use corvid_resolve::SymbolTable;

/// `ty` as source, or `None` when no source can name it (a function
/// value, an unresolved type). An imported struct is written by
/// `imported`, which knows how the session's imports name it.
pub fn type_source(
    ty: &Type,
    symbols: &SymbolTable,
    imported: &dyn Fn(&ImportedStructType) -> Option<TypeRef>,
) -> Option<String> {
    type_ref(ty, symbols, imported).map(|ty| ty.source_text())
}

fn type_ref(
    ty: &Type,
    symbols: &SymbolTable,
    imported: &dyn Fn(&ImportedStructType) -> Option<TypeRef>,
) -> Option<TypeRef> {
    let span = Span::new(0, 0);
    let inner = |ty: &Type| type_ref(ty, symbols, imported);
    Some(match ty {
        Type::Int => named_type("Int", span),
        Type::Float => named_type("Float", span),
        Type::Decimal => named_type("Decimal", span),
        Type::Duration => named_type("Duration", span),
        Type::Instant => named_type("Instant", span),
        Type::TimeZone => named_type("TimeZone", span),
        Type::ZonedTime => named_type("ZonedTime", span),
        Type::Currency => named_type("Currency", span),
        Type::Locale => named_type("Locale", span),
        Type::Bytes => named_type("Bytes", span),
        Type::Secret => named_type("Secret", span),
        Type::String => named_type("String", span),
        Type::Bool => named_type("Bool", span),
        Type::Nothing => named_type("Nothing", span),
        Type::Struct(id) => named_type(symbols.get(*id).name.clone(), span),
        Type::ImportedStruct(struct_ty) => imported(struct_ty)?,
        Type::List(item) => generic_type("List", vec![inner(item)?], span),
        Type::Map(k, v) => generic_type("Map", vec![inner(k)?, inner(v)?], span),
        Type::Stream(item) => generic_type("Stream", vec![inner(item)?], span),
        Type::Result(ok, err) => generic_type("Result", vec![inner(ok)?, inner(err)?], span),
        Type::Option(item) => generic_type("Option", vec![inner(item)?], span),
        Type::Conflict(row, _) => generic_type("Conflict", vec![inner(row)?], span),
        Type::Ranked(item) => generic_type("Ranked", vec![inner(item)?], span),
        Type::Weak(item, effects) => TypeRef::Weak {
            inner: Box::new(inner(item)?),
            effects: if effects.is_any() { None } else { Some(*effects) },
            span,
        },
        // Each keeps its own provenance: a tainted value never comes back
        // grounded.
        Type::Grounded(item) => generic_type("Grounded", vec![inner(item)?], span),
        Type::Tainted(item) => generic_type("Tainted", vec![inner(item)?], span),
        Type::Uncertain(item) => generic_type("Uncertain", vec![inner(item)?], span),
        Type::Partial(item) => generic_type("Partial", vec![inner(item)?], span),
        Type::ResumeToken(item) => generic_type("ResumeToken", vec![inner(item)?], span),
        Type::Upload(item) => generic_type("Upload", vec![inner(item)?], span),
        Type::Page(item) => generic_type("Page", vec![inner(item)?], span),
        Type::Response(item) => generic_type("Response", vec![inner(item)?], span),
        Type::TraceId => named_type("TraceId", span),
        Type::DbHandle => named_type("DbHandle", span),
        Type::JsonValue => named_type("JsonValue", span),
        Type::JsonBuilder => named_type("JsonBuilder", span),
        Type::JsonError => named_type("JsonError", span),
        Type::Failure => named_type("Failure", span),
        Type::FailureKind => named_type("FailureKind", span),
        Type::RegexMatch => named_type("RegexMatch", span),
        Type::Segment => named_type("Segment", span),
        Type::TextChunk => named_type("TextChunk", span),
        Type::Refused => named_type("Refused", span),
        Type::Embedding(of) => generic_type("Embedding", vec![named_type(of.model.clone(), span)], span),
        Type::ModelOutputs(outputs) => TypeRef::Qualified {
            alias: Ident::new(outputs.model.clone(), span),
            name: Ident::new(crate::ModelOutputs::NAME, span),
            span,
        },
        Type::RouteParams(_) if Type::actor() == *ty => named_type("Caller", span),
        Type::Tensor { element, shape } => TypeRef::Tensor {
            element: Ident::new(element.name(), span),
            shape: shape
                .iter()
                .map(|dim| match dim {
                    corvid_models::Dim::Fixed(size) => corvid_ast::TensorDim::Fixed { size: *size, span },
                    corvid_models::Dim::Named(name) => corvid_ast::TensorDim::Named(Ident::new(name.clone(), span)),
                })
                .collect(),
            span,
        },
        // `(Int, Int) -> Int`. A lambda's type is always `Safe`: what its
        // body calls is checked where the lambda is written, so the REPL
        // carries only a function whose body calls nothing
        // (`corvid-repl`'s `carried_function`).
        Type::Function { params, ret, .. } => TypeRef::Function {
            params: params.iter().map(inner).collect::<Option<Vec<_>>>()?,
            ret: Box::new(inner(ret)?),
            span,
        },
        Type::RouteParams(_) | Type::Unknown => return None,
    })
}

fn named_type(name: impl Into<String>, span: Span) -> TypeRef {
    TypeRef::Named {
        name: Ident::new(name, span),
        span,
    }
}

fn generic_type(name: &str, args: Vec<TypeRef>, span: Span) -> TypeRef {
    TypeRef::Generic {
        name: Ident::new(name, span),
        args,
        span,
    }
}
