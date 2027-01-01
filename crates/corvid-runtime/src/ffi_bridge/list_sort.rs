//! `list.sort()` in native code: the list's slots put in order where the
//! list is, by [`crate::list_order`], the order the interpreter uses.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::native_scalar::slot_string;
use corvid_abi::equality::EqualityLayout as Layout;

extern "C" {
    fn corvid_list_slots(payload: u64) -> *const u64;
}

/// Sorts the list `list`, whose items are of the kind `kind` (the
/// equality layout of `Int`, `Float` or `String`). Items only change
/// place, so none is counted again or let go.
///
/// # Safety
/// `list` must be a live native list whose items are of the kind `kind`.
#[no_mangle]
pub unsafe extern "C" fn corvid_list_sort(list: u64, kind: i64) {
    // SAFETY: a native list's first word is its length, and its slots
    // are that many words.
    let slots = unsafe {
        let length = *(list as *const i64) as usize;
        std::slice::from_raw_parts_mut(corvid_list_slots(list).cast_mut(), length)
    };
    // SAFETY: as this function's.
    unsafe { sort_slots(slots, kind) }
}

/// Sorts `slots`, values of the kind `kind`, in the order `list.sort()`
/// uses, with a stable sort. A sorted stream is sorted by this too, so a
/// list and a stream of the same items come out in one order.
///
/// # Safety
/// Each slot must be a live value of the kind `kind`.
pub(super) unsafe fn sort_slots(slots: &mut [u64], kind: i64) {
    match kind {
        k if k == Layout::Int as i64 => slots.sort_by(|a, b| crate::list_order::ints(*a as i64, *b as i64)),
        k if k == Layout::Float as i64 => slots.sort_by(|a, b| crate::list_order::floats(f64::from_bits(*a), f64::from_bits(*b))),
        // SAFETY: each slot of a list of text is a live string.
        k if k == Layout::String as i64 => slots.sort_by(|a, b| unsafe { crate::list_order::texts(slot_string(*a).as_str(), slot_string(*b).as_str()) }),
        _ => panic!("internal compiler error: a native list of layout {kind} has no order to sort by"),
    }
}
