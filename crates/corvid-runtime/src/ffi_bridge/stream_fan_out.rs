//! Stream fan-out in native code: `split_by`, `merge` and
//! `ordered_by("sorted")`, as the interpreter runs them
//! (`corvid-vm/src/interp/stream_ops.rs`).
//!
//! Each reads its source streams to their end with the `next` a `for` loop
//! uses (`prompt_stream_object::stream_next_checked`), so a streaming
//! agent's body, a prompt's stream and a stream made here are read alike,
//! with the deadlines, budgets and held failures a loop has. What each
//! makes is a stream of a native list's items, read one at a time.
//!
//! - Groups are told apart by Corvid's `==` on the key
//!   (`corvid_structural_eq`, with the layout code generation emits for
//!   the key's type), never by a text of it, so `0.0` and `-0.0` are one
//!   group and each `NaN` is a group of its own, as a map key is on the
//!   interpreter. A key is found among the groups by a hash that agrees
//!   with `==` (`equality::structural_hash`), so splitting costs one
//!   lookup per item, however many groups there are.
//! - A sorted stream is sorted by the sort `list.sort()` uses
//!   (`list_sort::sort_slots`), stable, so equal items keep their order.
//! - A source that fails while it is read fails the whole call: the items
//!   read so far and the sources are let go, the failure stays held, and
//!   the call answers null, which the test compiled code makes after it
//!   unwinds before anything reads.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::ffi::c_void;
use std::hash::{BuildHasher, Hasher};

use super::equality::{read_slot, structural_hash};
use super::prompt_stream_object::{stream_next_checked, stream_of_list, Failed};
use crate::merge_order::MergeOrder;

extern "C" {
    fn corvid_list_new(capacity: i64, typeinfo: *const c_void) -> *mut c_void;
    fn corvid_list_append(list: *mut c_void, slot: i64);
    fn corvid_list_slots(payload: u64) -> *const u64;
    fn corvid_release(payload: *const u8);
    fn corvid_structural_eq(layout: *const u32, left: u64, right: u64) -> u8;
}

/// Lets go of each item, when items are counted heap values.
///
/// # Safety
/// When `counted`, each item that is not 0 must be a live counted heap
/// value whose reference the caller hands over.
unsafe fn release_items(items: Vec<i64>, counted: bool) {
    if counted {
        for item in items.into_iter().filter(|item| *item != 0) {
            // SAFETY: a counted item that is not 0 is a live heap value
            // whose reference the caller hands over, as this function
            // requires.
            unsafe { corvid_release(item as *const u8) };
        }
    }
}

/// Lets go of a reference the caller gave, if there is one.
///
/// # Safety
/// `value` must be null or a live counted heap value whose reference the
/// caller hands over.
unsafe fn release(value: *const c_void) {
    if !value.is_null() {
        // SAFETY: `value` is not null, so it is a live heap value whose
        // reference the caller hands over, as this function requires.
        unsafe { corvid_release(value.cast()) };
    }
}

/// A new native list of the type `info` holding `items`, which it takes.
///
/// # Safety
/// `info` must be the typeinfo of a list whose items are `items`' kind,
/// and the list takes over each counted item's reference.
unsafe fn list_of(items: Vec<i64>, info: *const c_void) -> *mut c_void {
    // SAFETY: `info` is a list's typeinfo, as this function requires; the
    // allocator ends the program rather than return null.
    let list = unsafe { corvid_list_new(items.len() as i64, info) };
    for item in items {
        // SAFETY: `list` is the live list just made, with room for every
        // item, and `item` is of its items' kind, as this function requires.
        unsafe { corvid_list_append(list, item) };
    }
    list
}

/// Every item of `stream`, borrowed, in the order it gives them, after
/// `items`; `Err` when it fails, with what was read.
///
/// # Safety
/// `stream` must be a live native stream the caller holds, or null.
unsafe fn read_all(stream: *mut c_void, mut items: Vec<i64>) -> Result<Vec<i64>, Vec<i64>> {
    loop {
        let mut item = 0;
        // SAFETY: the caller holds `stream`, a live native stream or null,
        // as this function requires.
        match unsafe { stream_next_checked(stream, &mut item) } {
            Ok(true) => items.push(item),
            Ok(false) => return Ok(items),
            Err(Failed) => return Err(items),
        }
    }
}

/// `stream.split_by(field)`: the stream's items grouped by the value of
/// the field `field_offset` bytes into each record, under `==` for the
/// field's layout `key_layout`. The answer is a new list (of the type
/// `groups_info`) of new streams, one per group in the order its first
/// item arrived, each a list (of the type `items_info`) of the group's
/// items in arrival order. The stream, which the call takes, is let go.
///
/// # Safety
/// `stream` must be a live native stream of records the caller owns, or
/// null; `key_layout` the equality layout of the field at `field_offset`;
/// `items_info` and `groups_info` the typeinfos of a list of the records
/// and of a list of streams of them.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_split_by(
    stream: *mut c_void,
    field_offset: i64,
    key_layout: *const u32,
    items_info: *const c_void,
    groups_info: *const c_void,
) -> *mut c_void {
    // SAFETY: `stream` is a live native stream the caller owns, or null,
    // as this function's `# Safety` requires; it is read, then let go.
    let read = unsafe { read_all(stream, Vec::new()) };
    // SAFETY: as above; the call takes the caller's reference.
    unsafe { release(stream) };
    let items = match read {
        Ok(items) => items,
        Err(read) => {
            // SAFETY: a record is a counted heap value, and each read
            // record's reference is the call's.
            unsafe { release_items(read, true) };
            return std::ptr::null_mut();
        }
    };
    // Each group's key, read from its first record, which the group keeps
    // alive, and its records.
    let mut groups: Vec<(u64, Vec<i64>)> = Vec::new();
    // The groups whose key has each hash. A hash that agrees with `==`
    // finds the few groups a key can belong to, and `==` picks among them.
    // The seed is new for each split, so no stream can choose keys that
    // all share one hash.
    let seed = RandomState::new();
    let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
    for item in items {
        // SAFETY: a record's field slots are eight bytes apart, and the
        // field at `field_offset` has the layout `key_layout`.
        let key = unsafe { read_slot(key_layout, (item as *const u8).add(field_offset as usize).cast()) };
        let mut hasher = seed.build_hasher();
        // SAFETY: `key` was just read with the layout `key_layout`, and the
        // record holding it is alive.
        unsafe { structural_hash(key_layout, key, &mut hasher) };
        let candidates = by_hash.entry(hasher.finish()).or_default();
        // SAFETY: both keys have the layout `key_layout`, and each is held
        // alive by the record it was read from, which a group keeps.
        let found = candidates
            .iter()
            .copied()
            .find(|&group| unsafe { corvid_structural_eq(key_layout, groups[group].0, key) } != 0);
        match found {
            Some(group) => groups[group].1.push(item),
            None => {
                candidates.push(groups.len());
                groups.push((key, vec![item]));
            }
        }
    }
    // SAFETY: `items_info` is the typeinfo of a list of the records, and
    // each group's list takes over its records' references.
    let streams = groups
        .into_iter()
        .map(|(_, records)| stream_of_list(unsafe { list_of(records, items_info) } as i64, true) as i64)
        .collect();
    // SAFETY: `groups_info` is the typeinfo of a list of streams of the
    // records, and the list takes over each new stream.
    unsafe { list_of(streams, groups_info) }
}

/// `merge(streams)` in the order `order` (a [`MergeOrder`] code), and
/// `merge(streams).ordered_by(order)`: a new stream of every item of the
/// list of streams `streams`, which the call takes. A sorted merge sorts
/// by `sort_kind`, the items' equality layout.
///
/// # Safety
/// `streams` must be a live native list of native streams the caller
/// owns, or null; `items_info` the typeinfo of a list of their items;
/// `counted` whether an item is a counted heap value.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_merge(
    streams: *mut c_void,
    order: i64,
    sort_kind: i64,
    items_info: *const c_void,
    counted: i64,
) -> *mut c_void {
    let order = MergeOrder::of_code(order)
        .unwrap_or_else(|| panic!("internal compiler error: a stream merge in the order {order}"));
    let sources: Vec<*mut c_void> = if streams.is_null() {
        Vec::new()
    } else {
        // SAFETY: a native list's first word is its length, and its slots
        // are that many words; the list keeps each stream alive.
        unsafe {
            let length = (*(streams as *const i64)).max(0) as usize;
            std::slice::from_raw_parts(corvid_list_slots(streams as u64), length)
                .iter()
                .map(|slot| *slot as *mut c_void)
                .collect()
        }
    };
    let read = match order {
        // SAFETY: the list of sources keeps each stream alive while it is read.
        MergeOrder::Fifo | MergeOrder::Sorted => sources.iter().try_fold(Vec::new(), |items, source| unsafe { read_all(*source, items) }),
        // SAFETY: as above.
        MergeOrder::FairRoundRobin => unsafe { fair_round_robin(&sources) },
    };
    // SAFETY: `streams` is a live list the caller owns, or null, as this
    // function's `# Safety` requires; the call takes its reference.
    unsafe { release(streams) };
    // SAFETY: as this function's.
    unsafe { finish(read, order, sort_kind, items_info, counted != 0) }
}

/// `stream.ordered_by("sorted")` on a stream that is not a merge: a new
/// stream of its items in the order `list.sort()` uses, by `sort_kind`,
/// the items' equality layout. The stream, which the call takes, is let
/// go.
///
/// # Safety
/// `stream` must be a live native stream the caller owns, or null;
/// `items_info` the typeinfo of a list of its items; `counted` whether an
/// item is a counted heap value.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_sorted(stream: *mut c_void, sort_kind: i64, items_info: *const c_void, counted: i64) -> *mut c_void {
    // SAFETY: `stream` is a live native stream the caller owns, or null,
    // as this function's `# Safety` requires; it is read, then let go.
    let read = unsafe { read_all(stream, Vec::new()) };
    // SAFETY: as above; the call takes the caller's reference.
    unsafe { release(stream) };
    // SAFETY: as this function's.
    unsafe { finish(read, MergeOrder::Sorted, sort_kind, items_info, counted != 0) }
}

/// One item from each source that still has items, in turn, until every
/// source has ended, as the interpreter takes them.
///
/// # Safety
/// Each of `sources` must be a live native stream the caller holds, or
/// null.
unsafe fn fair_round_robin(sources: &[*mut c_void]) -> Result<Vec<i64>, Vec<i64>> {
    let mut active: Vec<bool> = vec![true; sources.len()];
    let mut remaining = sources.len();
    let mut items = Vec::new();
    while remaining > 0 {
        for (source, open) in sources.iter().zip(active.iter_mut()) {
            if !*open {
                continue;
            }
            let mut item = 0;
            // SAFETY: each source is a live native stream the caller holds,
            // or null, as this function requires.
            match unsafe { stream_next_checked(*source, &mut item) } {
                Ok(true) => items.push(item),
                Ok(false) => {
                    *open = false;
                    remaining -= 1;
                }
                Err(Failed) => return Err(items),
            }
        }
    }
    Ok(items)
}

/// The stream of what was read, sorted when `order` says so, or null with
/// what was read let go when a source failed.
///
/// # Safety
/// Each item read must be of the kind `sort_kind` when `order` sorts, and
/// of the list type `items_info`; `counted` says whether each is a counted
/// heap value whose reference the call holds.
unsafe fn finish(
    read: Result<Vec<i64>, Vec<i64>>,
    order: MergeOrder,
    sort_kind: i64,
    items_info: *const c_void,
    counted: bool,
) -> *mut c_void {
    let mut items = match read {
        Ok(items) => items,
        Err(read) => {
            // SAFETY: each read item's reference is the call's, and
            // `counted` says whether it is a heap value, as this function
            // requires.
            unsafe { release_items(read, counted) };
            return std::ptr::null_mut();
        }
    };
    if order == MergeOrder::Sorted {
        // SAFETY: a slot holds an item's bits, of the kind `sort_kind`.
        let slots = unsafe { std::slice::from_raw_parts_mut(items.as_mut_ptr().cast::<u64>(), items.len()) };
        // SAFETY: each slot holds an item of the kind `sort_kind`, as this
        // function requires.
        unsafe { super::list_sort::sort_slots(slots, sort_kind) };
    }
    // SAFETY: `items_info` is the typeinfo of a list of these items, and
    // the list takes over their references, as this function requires.
    stream_of_list(unsafe { list_of(items, items_info) } as i64, counted)
}
