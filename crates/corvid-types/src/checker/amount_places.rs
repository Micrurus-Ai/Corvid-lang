//! Whether an amount fits the currency it is shown in
//! ([an amount the page cannot show](../../../../docs/proposals/an-amount-the-page-cannot-show.md)).
//!
//! `format_currency` never rounds: an amount with more digits after the
//! point than its currency shows stops the program. So for every `Decimal`
//! that reaches it the checker works out how many digits after the point
//! the amount can have, from the source:
//!
//! - a number written in the source has the places it is written with;
//! - a field or parameter with `at_most_places(n)` has at most `n`;
//! - `x.round_half_even(n)` and the other rounding methods have exactly `n`;
//! - `a + b` and `a - b` have the larger of the two, `a * b` the two added,
//!   which is what `corvid_decimal` gives, on both engines;
//! - a local has what every value written to it can have;
//! - anything else is not known.
//!
//! With a currency written in the source, an amount that always has more
//! places than the currency shows is a compile error, because it stops on
//! every call; one that is not known to fit is a warning, because a program
//! that stores only what it rounded is correct where the compiler cannot
//! see it. With a currency chosen at run time, the amount fits when it was
//! rounded to that same currency's `minor_digits()`, or has no places.
//!
//! The facts are gathered while the program is checked (every value written
//! to a local, every parameter's rule) and each call is judged once the
//! whole file has been checked, so a write that comes after a call in the
//! source, as in a loop, is counted.

use super::Checker;
use crate::builtin_methods::{decimal_rounding_mode, number_literal_text};
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use crate::types::Type;
use corvid_ast::{BinaryOp, Expr, Literal, Span, UnaryOp};
use corvid_resolve::{Binding, LocalId};
use std::collections::{HashMap, HashSet};

/// What the checker gathers on the way through a file.
#[derive(Debug, Default)]
pub(super) struct AmountFacts {
    /// Every value written to a `Decimal` local: its first binding, each
    /// later assignment, and `x += y` as `x + y`.
    written: HashMap<LocalId, Vec<Expr>>,
    /// The `Decimal` locals bound by `x = value`. A local bound any other
    /// way (a loop's variable, a pattern) has a value the checker does not
    /// follow, so what is written to it later is not all it can hold.
    bound: HashSet<LocalId>,
    /// How many times each local is written, its binding included; a
    /// parameter's call counts as one.
    writes: HashMap<LocalId, u32>,
    /// Every local bound by `x = value` or as a parameter, whatever its type.
    named: HashSet<LocalId>,
    /// The places a `Decimal` parameter's rule allows, `None` when it has
    /// no `at_most_places`.
    params: HashMap<LocalId, Option<u8>>,
    /// Each `amount.format_currency(currency, locale)`.
    calls: Vec<FormatCall>,
}

#[derive(Debug)]
struct FormatCall {
    amount: Expr,
    currency: Expr,
    span: Span,
}

/// The locals being worked out while one call is judged, each with the
/// guess it is being worked out from and whether the guess was read; and
/// the locals already worked out.
#[derive(Default)]
struct Walk {
    assumed: HashMap<LocalId, (Places, bool)>,
    done: HashMap<LocalId, Places>,
}

/// The fewest and the most digits after the point an amount can have.
#[derive(Debug, Clone, PartialEq)]
struct Places {
    least: u8,
    most: Most,
}

#[derive(Debug, Clone, PartialEq)]
enum Most {
    Known(u8),
    /// At most what the currency this key names shows: the amount was
    /// rounded to `currency.minor_digits()`.
    CurrencyDigits(String),
    Unknown,
}

const MAX_SCALE: u8 = corvid_decimal::MAX_SCALE;

impl Places {
    fn exactly(n: u8) -> Self {
        Places { least: n, most: Most::Known(n) }
    }

    fn at_most(n: u8) -> Self {
        Places { least: 0, most: Most::Known(n) }
    }

    fn unknown() -> Self {
        Places { least: 0, most: Most::Unknown }
    }

    /// Where working out a local written from itself starts: no value
    /// yet, which any value widens.
    fn nothing_yet() -> Self {
        Places { least: MAX_SCALE, most: Most::Known(0) }
    }

    /// One of the two: a local written twice has either value.
    fn either(self, other: Places) -> Places {
        Places { least: self.least.min(other.least), most: larger(self.most, other.most) }
    }

    /// `a + b` and `a - b`: the larger scale of the two, exactly.
    fn sum(self, other: Places) -> Places {
        Places { least: self.least.max(other.least), most: larger(self.most, other.most) }
    }

    /// `a * b`: the two scales added. A product with more than 28 places
    /// drops trailing zeros down to 28 or stops, so 28 is the most.
    fn product(self, other: Places) -> Places {
        let least = (u16::from(self.least) + u16::from(other.least)).min(u16::from(MAX_SCALE)) as u8;
        let most = match (self.most, other.most) {
            (Most::Known(a), Most::Known(b)) => {
                Most::Known((u16::from(a) + u16::from(b)).min(u16::from(MAX_SCALE)) as u8)
            }
            (Most::Known(0), other) | (other, Most::Known(0)) => other,
            _ => Most::Unknown,
        };
        Places { least, most }
    }
}

/// The larger of two bounds on the most places.
fn larger(a: Most, b: Most) -> Most {
    match (a, b) {
        (Most::Known(a), Most::Known(b)) => Most::Known(a.max(b)),
        (Most::Known(0), other) | (other, Most::Known(0)) => other,
        (Most::CurrencyDigits(a), Most::CurrencyDigits(b)) if a == b => Most::CurrencyDigits(a),
        _ => Most::Unknown,
    }
}

/// "no digits", "1 digit", "2 digits".
pub(crate) fn digits_in_words(n: u8) -> String {
    match n {
        0 => "no digits".to_string(),
        1 => "1 digit".to_string(),
        n => format!("{n} digits"),
    }
}

/// A `Decimal` type, seen through the wrappers a method looks through.
fn is_decimal(ty: &Type) -> bool {
    match ty {
        Type::Decimal => true,
        Type::Grounded(inner) | Type::Tainted(inner) | Type::Uncertain(inner) => is_decimal(inner),
        _ => false,
    }
}

fn without_wrappers(ty: &Type) -> &Type {
    match ty {
        Type::Grounded(inner) | Type::Tainted(inner) | Type::Uncertain(inner) => without_wrappers(inner),
        other => other,
    }
}

/// The literal whole number an expression spells: the `2` of
/// `round_half_even(2)`.
fn literal_int(e: &Expr) -> Option<i64> {
    match e {
        Expr::Literal { value: Literal::Int(n), .. } => Some(*n),
        Expr::UnOp { op: UnaryOp::Neg, operand, .. } => literal_int(operand).map(|n| -n),
        Expr::UnOp { op: UnaryOp::Pos, operand, .. } => literal_int(operand),
        _ => None,
    }
}

/// `inv.amount` as written, for a value the message can name: a local, or
/// fields read from one.
fn written_path(e: &Expr) -> Option<String> {
    match e {
        Expr::Ident { name, .. } => Some(name.name.clone()),
        Expr::FieldAccess { target, field, .. } => Some(format!("{}.{}", written_path(target)?, field.name)),
        _ => None,
    }
}

impl<'a> Checker<'a> {
    /// A parameter is bound: its rule says how many places it can have.
    pub(super) fn note_amount_param(&mut self, local: LocalId, param: &corvid_ast::Param, ty: &Type) {
        *self.amounts.writes.entry(local).or_default() += 1;
        self.amounts.named.insert(local);
        if is_decimal(ty) {
            let places = param.refinement.as_ref().and_then(corvid_ast::Refinement::decimal_places);
            self.amounts.params.insert(local, places);
        }
    }

    /// `x = value`, a binding or an assignment, where `x` is `local`.
    pub(super) fn note_amount_binding(&mut self, local: LocalId, value: &Expr, ty: &Type) {
        *self.amounts.writes.entry(local).or_default() += 1;
        self.amounts.named.insert(local);
        if is_decimal(ty) {
            self.amounts.bound.insert(local);
        }
        // A whole number or a currency named once is read through its
        // name: `places = euro.minor_digits()`, `euro: Currency = "EUR"`.
        if is_decimal(ty) || matches!(without_wrappers(ty), Type::Int | Type::Currency) {
            self.amounts.written.entry(local).or_default().push(value.clone());
        }
    }

    /// `target = value` or `target op= value`.
    pub(super) fn note_amount_assignment(&mut self, target: &Expr, op: Option<BinaryOp>, value: &Expr, span: Span) {
        let Expr::Ident { name, .. } = super::stmt::assignment_root(target) else { return };
        let Some(Binding::Local(local)) = self.bindings.get(&name.span).cloned() else { return };
        *self.amounts.writes.entry(local).or_default() += 1;
        // Only a write to the local itself changes its value; a write to
        // one of its fields is held by that field's own rule.
        if !matches!(target, Expr::Ident { .. }) {
            return;
        }
        let ty = self.local_types.get(&local).cloned().unwrap_or(Type::Unknown);
        if !is_decimal(&ty) {
            return;
        }
        let written = match op {
            None => value.clone(),
            Some(op) => Expr::BinOp { op, left: Box::new(target.clone()), right: Box::new(value.clone()), span },
        };
        self.amounts.written.entry(local).or_default().push(written);
    }

    /// `amount.format_currency(currency, locale)`, judged once the whole
    /// file has been checked.
    pub(super) fn note_amount_formatted(&mut self, amount: &Expr, currency: &Expr, span: Span) {
        self.amounts.calls.push(FormatCall { amount: amount.clone(), currency: currency.clone(), span });
    }

    /// Judge every `format_currency` call of the file.
    pub(super) fn check_amounts_fit_their_currency(&mut self) {
        let calls = std::mem::take(&mut self.amounts.calls);
        for call in &calls {
            let places = self.places_of(&call.amount, &mut Walk::default());
            let amount = written_path(&call.amount);
            match self.written_currency(&call.currency) {
                Some(currency) => {
                    let digits = currency.minor_digits();
                    if places.least > digits {
                        self.errors.push(TypeError::new(
                            TypeErrorKind::AmountNeverFitsCurrency {
                                amount,
                                places: places.least,
                                currency: currency.to_string(),
                                digits,
                            },
                            call.span,
                        ));
                    } else if !matches!(places.most, Most::Known(most) if most <= digits) {
                        self.warnings.push(TypeWarning::new(
                            TypeWarningKind::AmountNotBoundedForCurrency {
                                amount,
                                currency: currency.to_string(),
                                digits: Some(digits),
                            },
                            call.span,
                        ));
                    }
                }
                None => {
                    let same_currency = self
                        .currency_key(&call.currency)
                        .is_some_and(|key| places.most == Most::CurrencyDigits(key));
                    if !same_currency && places.most != Most::Known(0) {
                        self.warnings.push(TypeWarning::new(
                            TypeWarningKind::AmountNotBoundedForCurrency {
                                amount,
                                currency: written_path(&call.currency).unwrap_or_else(|| "currency".to_string()),
                                digits: None,
                            },
                            call.span,
                        ));
                    }
                }
            }
        }
    }

    /// How many places `e` can have.
    fn places_of(&self, e: &Expr, walk: &mut Walk) -> Places {
        // A whole number in a `Decimal` sum has no places.
        if matches!(self.types.get(&e.span()).map(without_wrappers), Some(Type::Int)) {
            return Places::exactly(0);
        }
        match e {
            Expr::Literal { value, .. } => number_literal_text(value)
                .and_then(|text| corvid_decimal::Decimal::parse(&text).ok())
                .map_or_else(Places::unknown, |value| Places::exactly(value.scale())),
            Expr::UnOp { op: UnaryOp::Neg | UnaryOp::Pos, operand, .. } => self.places_of(operand, walk),
            Expr::BinOp { op: BinaryOp::Add | BinaryOp::Sub, left, right, .. } => {
                self.places_of(left, walk).sum(self.places_of(right, walk))
            }
            Expr::BinOp { op: BinaryOp::Mul, left, right, .. } => {
                self.places_of(left, walk).product(self.places_of(right, walk))
            }
            Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::Local(local)) => self.places_of_local(*local, walk),
                _ => Places::unknown(),
            },
            Expr::FieldAccess { target, field, .. } => {
                let Some(ty) = self.types.get(&target.span()) else { return Places::unknown() };
                self.record_decl(without_wrappers(ty))
                    .and_then(|record| record.fields.iter().find(|f| f.name.name == field.name))
                    .and_then(|f| f.refinement.as_ref())
                    .and_then(corvid_ast::Refinement::decimal_places)
                    .map_or_else(Places::unknown, Places::at_most)
            }
            Expr::Call { callee, args, .. } => match (callee.as_ref(), args.as_slice()) {
                (Expr::FieldAccess { target, field, .. }, [places])
                    if decimal_rounding_mode(&field.name).is_some()
                        && (self.types.get(&target.span()).is_some_and(is_decimal)
                            || matches!(target.as_ref(), Expr::BinOp { op: BinaryOp::Div, .. })) =>
                {
                    self.places_rounded_to(places)
                }
                _ => Places::unknown(),
            },
            _ => Places::unknown(),
        }
    }

    /// A local has what every value written to it can have, and what its
    /// rule allows when it is a parameter.
    ///
    /// A local written from itself, `total = total + row.amount`, is worked
    /// out by starting from "nothing yet" and going round until the answer
    /// stops changing: two places plus two places stays two, so a sum of
    /// ruled amounts in a loop is known to fit. Each round can only widen
    /// the answer and there are few widths, so it ends; the bound on rounds
    /// is a guard, and reaching it answers "not known".
    fn places_of_local(&self, local: LocalId, walk: &mut Walk) -> Places {
        if let Some((assumed, read)) = walk.assumed.get_mut(&local) {
            *read = true;
            return assumed.clone();
        }
        if let Some(done) = walk.done.get(&local) {
            return done.clone();
        }
        let followed = self.amounts.params.contains_key(&local) || self.amounts.bound.contains(&local);
        if !followed {
            return Places::unknown();
        }
        let outermost = walk.assumed.is_empty();
        let mut current = Places::nothing_yet();
        let mut answer = Places::unknown();
        for _ in 0..64 {
            walk.assumed.insert(local, (current.clone(), false));
            let mut each = Vec::new();
            if let Some(rule) = self.amounts.params.get(&local) {
                each.push(rule.map_or_else(Places::unknown, Places::at_most));
            }
            if let Some(values) = self.amounts.written.get(&local) {
                for value in values {
                    each.push(self.places_of(value, walk));
                }
            }
            let (_, read) = walk.assumed.remove(&local).expect("inserted above");
            let next = each.into_iter().reduce(Places::either).unwrap_or_else(Places::unknown);
            if !read || next == current {
                answer = next;
                break;
            }
            current = next;
        }
        // Still "nothing yet": no write that does not read the local itself.
        if matches!(answer.most, Most::Known(most) if answer.least > most) {
            answer = Places::unknown();
        }
        // An answer worked out under another local's guess is that guess's,
        // so only one worked out from nothing is kept.
        if outermost {
            walk.done.insert(local, answer.clone());
        }
        answer
    }

    /// The one value a local named once holds, read through its name.
    fn named_once(&self, e: &Expr) -> Option<&Expr> {
        let Expr::Ident { name, .. } = e else { return None };
        let Some(Binding::Local(local)) = self.bindings.get(&name.span) else { return None };
        if !self.amounts.named.contains(local) || self.amounts.writes.get(local) != Some(&1) {
            return None;
        }
        match self.amounts.written.get(local).map(Vec::as_slice) {
            Some([value]) => Some(value),
            _ => None,
        }
    }

    /// The currency an expression always names, when the source writes
    /// it: `"USD"`, or a local named once as `"USD"`.
    fn written_currency(&self, e: &Expr) -> Option<corvid_currency::Currency> {
        match e {
            Expr::Literal { value: Literal::String(code), .. } => corvid_currency::Currency::parse(code).ok(),
            Expr::Ident { .. } => self.named_once(e).and_then(|value| match value {
                Expr::Literal { value: Literal::String(code), .. } => corvid_currency::Currency::parse(code).ok(),
                _ => None,
            }),
            _ => None,
        }
    }

    /// `x.round_half_even(places)`: exactly `places` digits after the point.
    fn places_rounded_to(&self, places: &Expr) -> Places {
        if let Some(value) = self.named_once(places) {
            return self.places_rounded_to(value);
        }
        if let Some(n) = literal_int(places) {
            return match u8::try_from(n) {
                Ok(n) if n <= MAX_SCALE => Places::exactly(n),
                _ => Places::unknown(),
            };
        }
        // `round_half_even(currency.minor_digits())`.
        if let Expr::Call { callee, args, .. } = places {
            if let (Expr::FieldAccess { target, field, .. }, []) = (callee.as_ref(), args.as_slice()) {
                if field.name == "minor_digits" {
                    if let Some(currency) = self.written_currency(target) {
                        return Places::exactly(currency.minor_digits());
                    }
                    if let Some(key) = self.currency_key(target) {
                        return Places { least: 0, most: Most::CurrencyDigits(key) };
                    }
                }
            }
        }
        Places::unknown()
    }

    /// What names one currency value wherever it is read: a local written
    /// once, or a field of one. A local written twice, or a loop's
    /// variable, may name another currency by the time it is read again.
    fn currency_key(&self, e: &Expr) -> Option<String> {
        match e {
            Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::Local(local))
                    if self.amounts.named.contains(local) && self.amounts.writes.get(local) == Some(&1) =>
                {
                    Some(format!("{}", local.0))
                }
                _ => None,
            },
            Expr::FieldAccess { target, field, .. } => Some(format!("{}.{}", self.currency_key(target)?, field.name)),
            _ => None,
        }
    }
}
