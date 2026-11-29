//! Typing a call to an imported model file (B51): each argument against the
//! input it fills, from the signature the file declares, so a shape that
//! does not fit is a compile error whenever its sizes are known.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::model_table::LoadedModel;
use crate::types::Type;
use corvid_ast::{Expr, Span};
use corvid_models::Dim;
use std::collections::HashMap;

impl<'a> Checker<'a> {
    pub(super) fn check_model_call(&mut self, model: &str, loaded: LoadedModel, args: &[Expr], span: Span) -> Type {
        let mismatch = |problem: String| TypeErrorKind::ModelCallMismatch { model: model.to_string(), problem };
        let file = match loaded {
            LoadedModel::Tensors(file) => file,
            LoadedModel::Tokenizer(_) => {
                for arg in args {
                    let _ = self.check_expr(arg);
                }
                self.errors.push(TypeError::new(
                    TypeErrorKind::ModelNotCallable {
                        model: model.to_string(),
                        reason: "a tokenizer is not called with tensors; its `encode`, `decode` and `count` are planned (B51 N2)".to_string(),
                    },
                    span,
                ));
                return Type::Unknown;
            }
        };
        let signature = file.signature().clone();
        let arg_types: Vec<(Type, Span)> = args.iter().map(|arg| (self.check_expr(arg), arg.span())).collect();
        // Narrowed by refusing: several outputs need a record of them.
        let [output] = signature.outputs.as_slice() else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ModelNotCallable {
                    model: model.to_string(),
                    reason: format!(
                        "it has {} outputs, and a model with several outputs is not callable yet (planned: a record with a field per output)",
                        signature.outputs.len()
                    ),
                },
                span,
            ));
            return Type::Unknown;
        };
        if arg_types.len() != signature.inputs.len() {
            self.errors.push(TypeError::new(
                mismatch(format!(
                    "it takes {} input{} ({}), but was given {}",
                    signature.inputs.len(),
                    if signature.inputs.len() == 1 { "" } else { "s" },
                    signature.inputs.iter().map(|input| format!("`{}`: {}", input.name, input.type_text())).collect::<Vec<_>>().join(", "),
                    arg_types.len()
                )),
                span,
            ));
        }
        // A named dimension is one size within the call: two inputs that
        // both say `batch` must agree whenever both sizes are known.
        let mut named: HashMap<String, (u64, String)> = HashMap::new();
        for (spec, (ty, arg_span)) in signature.inputs.iter().zip(&arg_types) {
            let Type::Tensor { element, shape } = ty else {
                if !matches!(ty, Type::Unknown) {
                    self.errors.push(TypeError::new(
                        mismatch(format!("its input `{}` takes {}, but was given `{}`", spec.name, spec.type_text(), ty.display_name())),
                        *arg_span,
                    ));
                }
                continue;
            };
            let given = corvid_models::tensor_type_text(*element, shape);
            if *element != spec.element || shape.len() != spec.shape.len() {
                self.errors.push(TypeError::new(
                    mismatch(format!("its input `{}` takes {}, but was given {given}", spec.name, spec.type_text())),
                    *arg_span,
                ));
                continue;
            }
            for (index, (want, have)) in spec.shape.iter().zip(shape).enumerate() {
                match (want, have) {
                    (Dim::Fixed(want), Dim::Fixed(have)) if want != have => {
                        self.errors.push(TypeError::new(
                            mismatch(format!(
                                "its input `{}` takes {}, but was given {given}: dimension {} is {want}, not {have}",
                                spec.name,
                                spec.type_text(),
                                index + 1
                            )),
                            *arg_span,
                        ));
                    }
                    (Dim::Named(name), Dim::Fixed(have)) if name != "?" => match named.get(name) {
                        Some((first, first_input)) if first != have => {
                            self.errors.push(TypeError::new(
                                mismatch(format!(
                                    "`{name}` is {first} in input `{first_input}` but {have} in input `{}`; one call gives a named dimension one size",
                                    spec.name
                                )),
                                *arg_span,
                            ));
                        }
                        Some(_) => {}
                        None => {
                            named.insert(name.clone(), (*have, spec.name.clone()));
                        }
                    },
                    // An open or named size is checked when the call runs.
                    _ => {}
                }
            }
        }
        Type::Tensor { element: output.element, shape: output.shape.clone() }
    }

    /// `Tensor.float32(values, [1, 8])`: the values are a list of the
    /// element's Corvid type, and the shape a list whose integer literals
    /// are fixed sizes; any other size is open, checked when the call runs.
    pub(super) fn check_tensor_constructor(
        &mut self,
        element: corvid_models::ElementType,
        method: &str,
        args: &[Expr],
        params: &[Type],
    ) -> Type {
        for (arg, param) in args.iter().zip(params) {
            let got = self.check_expr_as(arg, Some(param));
            if !got.is_assignable_to(param) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: param.display_name(),
                        got: got.display_name(),
                        context: format!("argument to `Tensor.{method}`"),
                    },
                    arg.span(),
                ));
            }
        }
        let Some(shape_arg) = args.get(1) else { return Type::Unknown };
        let Expr::List { items, .. } = shape_arg else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ModelCallMismatch {
                    model: format!("Tensor.{method}"),
                    problem: "a tensor's shape is written as a list of its sizes, such as `[1, 8]`, so the compiler knows its rank".to_string(),
                },
                shape_arg.span(),
            ));
            return Type::Unknown;
        };
        let shape = items
            .iter()
            .map(|item| match item {
                Expr::Literal { value: corvid_ast::Literal::Int(n), .. } if *n >= 0 => Dim::Fixed(*n as u64),
                _ => Dim::Named("?".to_string()),
            })
            .collect();
        Type::Tensor { element, shape }
    }
}
