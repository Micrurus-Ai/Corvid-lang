//! Native tensors (native local models NL-1): which `Tensor` methods
//! native code lowers, and the runtime entry point each calls.
//!
//! A tensor is a runtime-owned object (`corvid_typeinfo_Tensor`); compiled
//! code retains, releases and passes it and calls the runtime for
//! everything else, so the constructors' rules, `shape()`, `to_list()`,
//! `==` and the printed form are the interpreter's
//! (`corvid-runtime/src/ffi_bridge/tensor_object.rs`).

use corvid_types::BuiltinMethodKind;

/// A runtime entry point a native tensor uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TensorOperation {
    /// `Tensor.float32(values, shape)` and the other constructors:
    /// `(element code, items list, shape list) -> tensor`; a broken
    /// rule stops the program in the runtime.
    New,
    /// `tensor.shape()`: `(tensor, fresh List<Int>) -> list`.
    Shape,
    /// `tensor.to_list()`: `(tensor, fresh list) -> list`.
    ToList,
    /// `a == b`: `(tensor, tensor) -> 1 or 0`.
    Eq,
    /// The printed form: `(tensor) -> String`.
    Display,
}

impl TensorOperation {
    pub fn all() -> [TensorOperation; 5] {
        use TensorOperation::*;
        [New, Shape, ToList, Eq, Display]
    }

    pub fn symbol(self) -> &'static str {
        use TensorOperation::*;
        match self {
            New => "corvid_tensor_new",
            Shape => "corvid_tensor_shape",
            ToList => "corvid_tensor_to_list",
            Eq => "corvid_tensor_eq",
            Display => "corvid_tensor_display",
        }
    }

    pub fn arity(self) -> usize {
        use TensorOperation::*;
        match self {
            New => 3,
            Shape | ToList | Eq => 2,
            Display => 1,
        }
    }
}

/// Whether native code lowers `kind`: the five constructors, `shape()`,
/// `to_list()`, and an embedding's `values()` (NL-3b), which is its
/// tensor's `to_list()`.
pub fn is_native_tensor_method(kind: BuiltinMethodKind) -> bool {
    kind.tensor_constructor_element().is_some()
        || matches!(kind, BuiltinMethodKind::TensorShape | BuiltinMethodKind::TensorToList | BuiltinMethodKind::EmbeddingValues)
}

/// The element code the runtime's constructor takes, from the one
/// numbering the runtime defines.
pub fn element_code(element: corvid_models::ElementType) -> i64 {
    corvid_runtime::ffi_bridge::tensor_object::element_code(element)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_distinct() {
        let mut symbols: Vec<_> = TensorOperation::all().iter().map(|op| op.symbol()).collect();
        symbols.sort();
        symbols.dedup();
        assert_eq!(symbols.len(), TensorOperation::all().len());
    }

    #[test]
    fn every_constructor_and_reader_is_native() {
        use BuiltinMethodKind::*;
        for kind in [TensorFromFloat32, TensorFromFloat64, TensorFromInt64, TensorFromInt32, TensorFromBool, TensorShape, TensorToList] {
            assert!(is_native_tensor_method(kind), "{kind:?}");
        }
        assert!(is_native_tensor_method(EmbeddingValues), "an embedding's values are its tensor's list");
    }
}
