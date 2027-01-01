//! One row `show_each` draws, in native code
//! (docs/proposals/one-row-that-cannot-be-shown.md).
//!
//! The compiled function that draws one row opens a row scope as it
//! begins and closes it as it returns. Inside the scope a stop in pure
//! code is held in the failure slot, as it is inside a library's call,
//! and the calc, compiled with the tests a library's code has after each
//! operation that can stop, unwinds by its ordinary returns with every
//! reference count exact. The row's function then gives Corvid's mark in
//! the row's place, and closing the scope takes the held stop and records
//! it through [`crate::row_not_shown::record`], the one function the
//! interpreter records a row with.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::abi::CorvidString;
use std::cell::RefCell;

/// The row a scope draws: its place, the list's length and the calc.
struct Row {
    position: usize,
    of: usize,
    calc: String,
}

thread_local! {
    /// The rows being drawn, innermost last: a calc may draw a list of its
    /// own with `show_each`.
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
}

/// Whether this thread is drawing a row, so a stop in pure code is held
/// for the row's function and not the end of the program.
pub(crate) fn in_row_scope() -> bool {
    ROWS.with(|rows| !rows.borrow().is_empty())
}

/// Opens the scope of row `position` of `of`, drawn by `calc`.
///
/// # Safety
/// `calc` must be a live Corvid String.
#[no_mangle]
pub unsafe extern "C" fn corvid_row_scope_begin(position: i64, of: i64, calc: CorvidString) {
    // SAFETY: the caller promises `calc` is a live Corvid string.
    let calc = unsafe { super::strings::borrow_corvid_string(&calc) }.to_string();
    let row = Row { position: usize::try_from(position).unwrap_or(0), of: usize::try_from(of).unwrap_or(0), calc };
    ROWS.with(|rows| rows.borrow_mut().push(row));
}

/// Closes the innermost row scope. A stop held while the row was drawn is
/// taken from the slot and recorded in the run's trace and the server's
/// log; the row's function has already given the mark in its place.
#[no_mangle]
pub extern "C" fn corvid_row_scope_end() {
    let Some(row) = ROWS.with(|rows| rows.borrow_mut().pop()) else {
        // An end without its begin is a compiler bug; going on would hold
        // stops nothing takes.
        say!("corvid: internal error: a row was finished without being started");
        std::process::abort();
    };
    let Some((message, reason)) = super::outage::take_row_stop() else { return };
    let reason = reason.as_deref().unwrap_or_else(|| reason_of(&message));
    let shown = crate::row_not_shown::RowNotShown { position: row.position, of: row.of, calc: &row.calc, key: None, reason };
    match super::state::bridge_if_initialized() {
        Some(bridge) => crate::row_not_shown::record(&bridge.corvid_runtime(), &shown),
        None => say!("{}", shown.log_line()),
    }
}

/// What stopped the row, in the words the interpreter records: the line a
/// stopped program prints, without its `corvid: runtime error: ` opening.
fn reason_of(message: &str) -> &str {
    message.strip_prefix("corvid: runtime error: ").or_else(|| message.strip_prefix("corvid: ")).unwrap_or(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_the_stop_without_its_opening() {
        assert_eq!(reason_of("corvid: runtime error: division by zero"), "division by zero");
        assert_eq!(reason_of("corvid: the host passed NaN"), "the host passed NaN");
        assert_eq!(reason_of("integer overflow"), "integer overflow");
    }
}
