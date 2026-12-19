//! The forms of a program, each numbered when the program is compiled
//! (docs/proposals/a-refused-form-keeps-its-buttons-words.md).
//!
//! Every `form_for` call in the source is one form. Lowering gives each a
//! number, written on the call as its last argument and listed in
//! `IrFile::forms` with what the form posts to and the words on its
//! button, when the source writes those words as text. A form that is
//! refused says which form it is by that number, so the server draws its
//! own button again and takes no words from the request.
//!
//! A number is fixed by where the call stands in the source, never by the
//! order a page happens to draw its forms in: the same program compiled
//! twice numbers its forms alike, and the interpreter and native code read
//! one number from one call. [`FormNumbers::number`] is the one place a
//! number is given and [`form_number`] the one place it is read.

use crate::types::{IrExpr, IrExprKind, IrLiteral};
use corvid_ast::{Expr, Literal, Span};
use corvid_types::{BuiltinMethodKind, Type};
use std::cell::RefCell;

/// One `form_for` call of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrForm {
    /// The form's number: 1 for the first form lowered, and so on.
    pub number: u32,
    /// What the form posts to.
    pub target: IrFormTarget,
    /// The words on the form's button, when the source writes them as
    /// text: `form_for(place_hold, "Hold this book")`. `None` for words
    /// worked out as the program runs, which the compiler cannot read.
    pub label: Option<String>,
}

/// What a form posts to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrFormTarget {
    /// An action, by the path its form posts to: `/actions/place_hold`.
    Action(String),
    /// A route, as `form_for` names it: `POST /books`.
    Route(String),
}

/// The forms numbered so far while one file is lowered.
pub(crate) struct FormNumbers {
    /// How many forms the files lowered before this one hold: a program
    /// of several files numbers its forms in one run, with no number
    /// given twice.
    before: u32,
    forms: RefCell<Vec<IrForm>>,
}

impl FormNumbers {
    /// Numbers that follow the `before` forms already numbered.
    pub(crate) fn after(before: usize) -> Self {
        Self { before: u32::try_from(before).expect("a program has fewer forms than a u32 counts"), forms: RefCell::new(Vec::new()) }
    }

    /// Give the next number to the form that posts to `target` with the
    /// button `label`, and return it as the argument its call carries.
    pub(crate) fn number(&self, target: IrFormTarget, label: &Expr, span: Span) -> IrExpr {
        let mut forms = self.forms.borrow_mut();
        let number = self.before + u32::try_from(forms.len()).expect("a program has fewer forms than a u32 counts") + 1;
        forms.push(IrForm { number, target, label: written_text(label) });
        IrExpr { kind: IrExprKind::Literal(IrLiteral::Int(i64::from(number))), ty: Type::Int, span }
    }

    /// Every form numbered here, in order, leaving none behind.
    pub(crate) fn take(&self) -> Vec<IrForm> {
        self.forms.take()
    }
}

/// The text of a label the source writes as text.
fn written_text(label: &Expr) -> Option<String> {
    match label {
        Expr::Literal { value: Literal::String(text), .. } => Some(text.clone()),
        _ => None,
    }
}

/// The number of the form a lowered `form_for` call draws: the argument
/// after its two own, which [`FormNumbers::number`] wrote. `None` for any
/// other call.
pub fn form_number(kind: BuiltinMethodKind, args: &[IrExpr]) -> Option<u32> {
    if !matches!(
        kind,
        BuiltinMethodKind::RouteForm | BuiltinMethodKind::ActionForm | BuiltinMethodKind::BlankRouteForm | BuiltinMethodKind::BlankActionForm
    ) {
        return None;
    }
    match args.get(2)?.kind {
        IrExprKind::Literal(IrLiteral::Int(number)) => u32::try_from(number).ok(),
        _ => None,
    }
}
