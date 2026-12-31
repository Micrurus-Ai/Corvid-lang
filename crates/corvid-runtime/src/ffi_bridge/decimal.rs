//! Native entry points for `Decimal`.
//!
//! Native code holds a `Decimal` as a Corvid String containing its
//! exact canonical text, the text `Decimal::to_string` writes and the
//! JSON form carries (`"2.50"`). Every operator and method is one call
//! here: the entry point parses its operands with `corvid_decimal`,
//! computes with `corvid_decimal`, the code the interpreter calls, and
//! returns the canonical text of the result. Both tiers therefore share
//! every digit rule and every error message.
//!
//! Operands are borrowed; a returned String is a fresh +1 the caller
//! owns. A `DecimalError` stops the program the way the interpreter's
//! arithmetic error does, with the same message.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::native_scalar::{canonical, slot_string};
use super::strings::{borrow_corvid_string, string_from_rust, string_from_str};
use crate::abi::CorvidString;
use corvid_decimal::{Decimal, DecimalError, RoundingMode};

fn checked<T: super::outage::Placeholder>(result: Result<T, DecimalError>) -> T {
    result.unwrap_or_else(|error| super::outage::held_or_trap_arithmetic(&error))
}

impl super::outage::Placeholder for Decimal {
    fn placeholder() -> Self {
        Decimal::ZERO
    }
}

/// The value a native Decimal slot holds.
///
/// # Safety
/// `value` must be a live Corvid string written by this module or by a
/// compiler-emitted Decimal literal.
pub(crate) unsafe fn decimal_of(value: &CorvidString) -> Decimal {
    // SAFETY: the caller gives a live Decimal string.
    unsafe { canonical(value, "Decimal", Decimal::parse) }
}

/// The result as a native Decimal: its canonical text, written on the
/// stack and copied once into the new String.
fn text_of(value: Decimal) -> CorvidString {
    string_from_str(&value.canonical_text())
}

macro_rules! decimal_binary {
    ($symbol:ident, $method:ident) => {
        /// # Safety
        /// Both operands must be live native Decimal strings.
        #[no_mangle]
        pub unsafe extern "C" fn $symbol(left: CorvidString, right: CorvidString) -> CorvidString {
            // SAFETY: the operands are live Decimal strings, as the caller promises.
            let (a, b) = unsafe { (decimal_of(&left), decimal_of(&right)) };
            text_of(checked(a.$method(&b)))
        }
    };
}

decimal_binary!(corvid_decimal_add, checked_add);
decimal_binary!(corvid_decimal_sub, checked_sub);
decimal_binary!(corvid_decimal_mul, checked_mul);
decimal_binary!(corvid_decimal_rem, checked_rem);

/// `-d`.
///
/// # Safety
/// The operand must be a live native Decimal string.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_negate(value: CorvidString) -> CorvidString {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    text_of(unsafe { decimal_of(&value) }.negate())
}

/// `d.abs()`.
///
/// # Safety
/// The operand must be a live native Decimal string.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_abs(value: CorvidString) -> CorvidString {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    text_of(unsafe { decimal_of(&value) }.abs())
}

/// Numeric order: -1, 0 or 1. Equal values with different scales
/// (`1.0`, `1.00`) compare as 0.
///
/// # Safety
/// Both operands must be live native Decimal strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_compare(left: CorvidString, right: CorvidString) -> i64 {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    let (a, b) = unsafe { (decimal_of(&left), decimal_of(&right)) };
    a.cmp(&b) as i64
}

/// 1 when `value` is outside `between(min, max)`, by the rule the
/// interpreter asks (`Refinement::admits_decimal`): compared exactly, the
/// bounds as the program wrote them.
///
/// # Safety
/// All three must be live native Decimal strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_outside(value: CorvidString, min: CorvidString, max: CorvidString) -> i64 {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    let (value, min, max) = unsafe { (decimal_of(&value), decimal_of(&min), decimal_of(&max)) };
    i64::from(!corvid_ast::Refinement::DecimalBetween { min, max, message: None }.admits_decimal(&value))
}

/// 1 when `value` breaks `at_most_places(places)`, joined to
/// `between(min, max)` when `ranged` is 1, by the rule the interpreter
/// asks (`Refinement::admits_decimal`): places are counted as written, so
/// `1.500` has three. When `ranged` is 0 the bounds are not read.
///
/// # Safety
/// `value` must be a live native Decimal string, and `min` and `max` too
/// when `ranged` is 1.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_breaks_places(value: CorvidString, places: i64, ranged: i64, min: CorvidString, max: CorvidString) -> i64 {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    let value = unsafe { decimal_of(&value) };
    // SAFETY: when `ranged` is 1 the bounds are live Decimal strings, as the caller promises.
    let range = (ranged != 0).then(|| unsafe { corvid_ast::DecimalRange { min: decimal_of(&min), max: decimal_of(&max) } });
    let places = u8::try_from(places).expect("the checker holds places to 0 through 28");
    i64::from(!corvid_ast::Refinement::AtMostPlaces { places, range, message: None }.admits_decimal(&value))
}

/// `n.to_decimal()`, and the exact widening of an `Int` operand.
#[no_mangle]
pub extern "C" fn corvid_decimal_from_int(value: i64) -> CorvidString {
    text_of(Decimal::from_int(value))
}

/// `x.to_decimal()` on a `Float`; traps on NaN and infinity.
#[no_mangle]
pub extern "C" fn corvid_decimal_from_float(value: f64) -> CorvidString {
    text_of(checked(Decimal::from_float(value)))
}

/// `d.to_float()`.
///
/// # Safety
/// The operand must be a live native Decimal string.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_to_float(value: CorvidString) -> f64 {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    unsafe { decimal_of(&value) }.to_float()
}

/// `d.to_int_truncated()`; traps outside the `Int` range.
///
/// # Safety
/// The operand must be a live native Decimal string.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_to_int_truncated(value: CorvidString) -> i64 {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    checked(unsafe { decimal_of(&value) }.to_int_truncated())
}

/// `d.scale()`.
///
/// # Safety
/// The operand must be a live native Decimal string.
#[no_mangle]
pub unsafe extern "C" fn corvid_decimal_scale(value: CorvidString) -> i64 {
    // SAFETY: the operands are live Decimal strings, as the caller promises.
    i64::from(unsafe { decimal_of(&value) }.scale())
}

macro_rules! decimal_rounding {
    ($round:ident, $divide:ident, $mode:expr) => {
        /// `d.round_<mode>(places)`.
        ///
        /// # Safety
        /// The operand must be a live native Decimal string.
        #[no_mangle]
        pub unsafe extern "C" fn $round(value: CorvidString, places: i64) -> CorvidString {
            // SAFETY: the operands are live Decimal strings, as the caller promises.
            text_of(checked(unsafe { decimal_of(&value) }.round(places, $mode)))
        }

        /// `(a / b).round_<mode>(places)`, rounded once.
        ///
        /// # Safety
        /// Both operands must be live native Decimal strings.
        #[no_mangle]
        pub unsafe extern "C" fn $divide(left: CorvidString, right: CorvidString, places: i64) -> CorvidString {
            // SAFETY: the operands are live Decimal strings, as the caller promises.
            let (a, b) = unsafe { (decimal_of(&left), decimal_of(&right)) };
            text_of(checked(a.divide(&b, places, $mode)))
        }
    };
}

decimal_rounding!(corvid_decimal_round_half_even, corvid_decimal_divide_round_half_even, RoundingMode::HalfEven);
decimal_rounding!(corvid_decimal_round_half_up, corvid_decimal_divide_round_half_up, RoundingMode::HalfUp);
decimal_rounding!(corvid_decimal_round_toward_zero, corvid_decimal_divide_round_toward_zero, RoundingMode::TowardZero);
decimal_rounding!(
    corvid_decimal_round_away_from_zero,
    corvid_decimal_divide_round_away_from_zero,
    RoundingMode::AwayFromZero
);
decimal_rounding!(corvid_decimal_round_floor, corvid_decimal_divide_round_floor, RoundingMode::Floor);
decimal_rounding!(corvid_decimal_round_ceiling, corvid_decimal_divide_round_ceiling, RoundingMode::Ceiling);

/// `text.parse_decimal()`: writes the Decimal or the error message into
/// a native `Result<Decimal, String>` payload slot and returns its tag,
/// 0 for Ok and 1 for Err, as `corvid_string_parse_int` does.
/// `Decimal::parse_user_text` writes the message both tiers return.
///
/// # Safety
/// The receiver must remain a live Corvid string for this call, and
/// `payload` must point to a writable native Result payload slot; the
/// written String is owned by the Result.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_parse_decimal(value: CorvidString, payload: *mut CorvidString) -> i64 {
    // SAFETY: the receiver is live for this call.
    let text = unsafe { borrow_corvid_string(&value) };
    let (tag, written) = match Decimal::parse_user_text(text) {
        Ok(decimal) => (0, decimal.to_string()),
        Err(message) => (1, message),
    };
    // SAFETY: the caller passes an aligned, writable Result payload slot.
    unsafe { payload.write(string_from_rust(written)) };
    tag
}

/// Whether two native Decimal slots hold the same number, for
/// structural equality of records, lists and options: `1.0` equals
/// `1.00`, as `Decimal`'s own equality says.
///
/// # Safety
/// Both slots must hold live native Decimal strings.
pub(crate) unsafe fn slots_equal(left: u64, right: u64) -> bool {
    // SAFETY: both slots hold live Decimal strings, as the caller promises.
    unsafe { decimal_of(&slot_string(left)) == decimal_of(&slot_string(right)) }
}

/// A native Decimal slot's hash, by value: equal slots (`1.0`, `1.00`)
/// hash alike, as [`slots_equal`] compares them.
///
/// # Safety
/// The slot must hold a live native Decimal string.
pub(crate) unsafe fn slot_hash(slot: u64, mut state: &mut dyn std::hash::Hasher) {
    // SAFETY: the slot holds a live Decimal string, as the caller promises.
    std::hash::Hash::hash(&unsafe { decimal_of(&slot_string(slot)) }, &mut state);
}
