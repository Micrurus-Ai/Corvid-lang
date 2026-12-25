//! `items.show_each(draw)`: a list drawn one row at a time
//! (docs/proposals/one-row-that-cannot-be-shown.md).
//!
//! The engines catch a stop in `draw` and give Corvid's mark in the row's
//! place. That is safe only because `draw` only computes, so a row that
//! stops halfway changed nothing; and it hides nothing only because what
//! `draw` gives is drawn, so the mark stands where the row would. The
//! checker holds both: `draw` names a `calc`, and the calc gives
//! `std:ui`'s `View` or a table's row, a `List<View>`.

use super::import_call::is_std_ui;
use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use crate::types::Type;
use corvid_ast::Expr;
use corvid_resolve::{Binding, DeclKind};

impl<'a> Checker<'a> {
    /// Check the one argument of `show_each`, already typed as `draw_ty`.
    pub(super) fn check_show_each(&mut self, draw: &Expr, draw_ty: &Type) {
        if !self.names_a_calc(draw) {
            // An agent's name given here was told to be called with `()`;
            // what this place takes is a calc's name, which the one error
            // below says.
            let at = draw.span();
            self.errors.retain(|error| !(matches!(error.kind, TypeErrorKind::BareFunctionReference { .. }) && error.span == at));
            self.errors.push(TypeError::new(TypeErrorKind::ShowEachNeedsCalc { given: describe(draw) }, draw.span()));
            return;
        }
        let Type::Function { ret, .. } = draw_ty else { return };
        if matches!(**ret, Type::Unknown) || draws_a_view(ret) {
            return;
        }
        let name = match draw {
            Expr::Ident { name, .. } => name.name.clone(),
            _ => String::new(),
        };
        self.errors.push(TypeError::new(TypeErrorKind::ShowEachNeedsView { calc: name, gives: self.type_name(ret) }, draw.span()));
    }

    /// Whether `expr` is the name of a `calc`, declared here or brought in
    /// with `use`.
    fn names_a_calc(&self, expr: &Expr) -> bool {
        let Expr::Ident { name, .. } = expr else { return false };
        let Some(Binding::Decl(def_id)) = self.bindings.get(&name.span) else { return false };
        match self.symbols.get(*def_id).kind {
            DeclKind::Fn => true,
            DeclKind::ImportedUse => self
                .module_resolution
                .and_then(|modules| modules.lookup_imported_use(&name.name))
                .is_some_and(|target| matches!(target.export.kind, DeclKind::Fn)),
            _ => false,
        }
    }
}

/// Whether `ty` is `std:ui`'s `View`, or a list of it.
fn draws_a_view(ty: &Type) -> bool {
    let is_view = |ty: &Type| matches!(ty, Type::ImportedStruct(imported) if imported.name == "View" && is_std_ui(std::path::Path::new(&imported.module_path)));
    match ty {
        Type::List(item) => is_view(item),
        other => is_view(other),
    }
}

/// What was given in place of a calc's name, for the message.
fn describe(expr: &Expr) -> &'static str {
    match expr {
        Expr::Lambda { .. } => "a lambda",
        Expr::Ident { .. } => "a name that is not a calc",
        _ => "an expression",
    }
}
