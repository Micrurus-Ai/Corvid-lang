//! How two native values compare with `==`, and the hash that agrees
//! with it, walked over the compiler's comparison layout.

#![deny(clippy::undocumented_unsafe_blocks)]

use corvid_abi::equality::EqualityLayout as Layout;
use std::collections::{HashMap, HashSet};

extern "C" {
    fn corvid_string_eq(a: u64, b: u64) -> i64;
    fn corvid_ordered_map_entries(map: u64) -> *const u64;
    fn corvid_ordered_map_key_kind(map: u64) -> i64;
    fn corvid_list_slots(payload: u64) -> *const u64;
}

/// The value a field slot holds, for a field of type `layout`. Field slots
/// are eight bytes apart, but a `Bool` field initializes only one byte, so
/// that byte alone is read.
///
/// # Safety
/// `layout` must point at a node of the compiler's comparison table, and
/// `slot` at a live field slot of that type.
pub(super) unsafe fn read_slot(layout: *const u32, slot: *const u64) -> u64 {
    // SAFETY: the caller gives a node of the compiler's table.
    if unsafe { *layout } == Layout::Bool as u32 {
        // SAFETY: a `Bool` slot's first byte is initialized.
        unsafe { *slot.cast::<u8>() as u64 }
    } else {
        // SAFETY: any other slot is a whole initialized word.
        unsafe { *slot }
    }
}

/// Whether two keys of a native map compare equal by value, for a map
/// whose keys are a text-held scalar, an `Int` or a `Bool` (`kind` is the
/// key's layout). A `String` key never reaches it.
///
/// # Safety
/// `a` and `b` must be live native values of the key kind.
#[no_mangle]
pub unsafe extern "C" fn corvid_map_keys_equal(kind: i64, a: u64, b: u64) -> i64 {
    // An `Int` or `Bool` key is held as its value.
    if kind == Layout::Int as i64 || kind == Layout::Bool as i64 {
        return i64::from(a == b);
    }
    let slots_equal = text_scalar_equality(kind as u32)
        .unwrap_or_else(|| panic!("internal compiler error: a native map key of layout {kind} has no by-value comparison"));
    // SAFETY: both keys are live values of `kind`, as the caller promises,
    // and `slots_equal` is that kind's own comparison.
    i64::from(a == b || unsafe { slots_equal(a, b) })
}

/// A native map key's hash, agreeing with how the map compares its keys
/// ([`corvid_map_keys_equal`], and `corvid_string_eq` for a `String`): two
/// keys it calls equal hash alike, so the map's index finds a key with one
/// probe and confirms it by that comparison.
///
/// The hash is seeded once per process at random, so keys sent by a caller
/// cannot be chosen to collide and make every lookup slow. A map's order
/// is its entries', never its index's, so the seed changes no answer.
/// `Bytes`, `Secret` and `Tensor` keys hash by their kind alone, as
/// [`structural_hash`] hashes them, since they compare in constant time or
/// by their whole contents.
///
/// # Safety
/// `key` must be a live native value of the key kind.
#[no_mangle]
pub unsafe extern "C" fn corvid_map_key_hash(kind: i64, key: u64) -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static SEED: std::sync::OnceLock<std::collections::hash_map::RandomState> = std::sync::OnceLock::new();
    let mut state = SEED.get_or_init(std::collections::hash_map::RandomState::new).build_hasher();
    if kind == Layout::Int as i64 || kind == Layout::Bool as i64 {
        state.write_u64(key);
    } else if kind == Layout::String as i64 {
        // SAFETY: a `String` key is a live string descriptor, which
        // `CorvidString` wraps without owning (it has no `Drop`).
        let text: crate::abi::CorvidString = unsafe { std::mem::transmute(key) };
        // SAFETY: the descriptor is live for this call, as above.
        state.write(unsafe { text.as_str() }.as_bytes());
    } else {
        state.write_u32(kind as u32);
        // SAFETY: as the caller promises, `key` is a live value of `kind`.
        unsafe { text_scalar_hash(kind as u32, key, &mut state) };
    }
    state.finish()
}

/// How two slots of a text-held scalar compare by value, or `None` when
/// `kind` is not one: `1.0` equals `1.00`, an instant equals itself however
/// its text writes the fraction, and two byte strings compare in constant
/// time. Each function asks for two live slots of its kind.
fn text_scalar_equality(kind: u32) -> Option<unsafe fn(u64, u64) -> bool> {
    Some(match kind {
        k if k == Layout::Decimal as u32 => super::decimal::slots_equal,
        k if k == Layout::Duration as u32 => super::time::duration_slots_equal,
        k if k == Layout::Instant as u32 => super::time::instant_slots_equal,
        k if k == Layout::TimeZone as u32 => super::time::time_zone_slots_equal,
        k if k == Layout::ZonedTime as u32 => super::time::zoned_time_slots_equal,
        k if k == Layout::Currency as u32 => super::currency::currency_slots_equal,
        k if k == Layout::Locale as u32 => super::currency::locale_slots_equal,
        k if k == Layout::Bytes as u32 => super::bytes::slots_equal,
        k if k == Layout::Secret as u32 => super::secret_object::slots_equal,
        k if k == Layout::Tensor as u32 => super::tensor_object::slots_equal,
        k if k == Layout::DbHandle as u32 => super::db_handle_object::slots_equal,
        k if k == Layout::JsonValue as u32 => super::json_value_object::slots_equal,
        k if k == Layout::JsonBuilder as u32 => super::json_builder_object::slots_equal,
        _ => return None,
    })
}

/// # Safety
/// Both values must be live native values matching the compiler-emitted layout.
/// Every child offset in the layout must reference a valid comparison node.
#[no_mangle]
pub unsafe extern "C" fn corvid_structural_eq(layout: *const u32, left: u64, right: u64) -> u8 {
    let mut pending = vec![(layout, left, right)];
    let mut visited = HashSet::new();
    while let Some((node, a, b)) = pending.pop() {
        // SAFETY: all nodes originate in the compiler-emitted table. Payload
        // traversal uses only the selected variant and its declared fields.
        unsafe {
            let kind = *node;
            if kind == Layout::Float as u32 {
                if f64::from_bits(a) != f64::from_bits(b) {
                    return 0;
                }
                continue;
            }
            if kind == Layout::Int as u32
                || kind == Layout::Bool as u32
                || kind == Layout::Identity as u32
            {
                if a != b {
                    return 0;
                }
                continue;
            }
            if kind == Layout::String as u32 {
                if a != b && corvid_string_eq(a, b) == 0 {
                    return 0;
                }
                continue;
            }
            if let Some(slots_equal) = text_scalar_equality(kind) {
                if a != b && !slots_equal(a, b) {
                    return 0;
                }
                continue;
            }
            if !visited.insert((node, a, b)) {
                continue;
            }
            let child = |index: usize| layout.add(*node.add(index) as usize);
            let lhs = a as *const u64;
            let rhs = b as *const u64;
            let mut enqueue = |ty, x, y| pending.push((ty, read_slot(ty, x), read_slot(ty, y)));
            if kind == Layout::GroundedNumber as u32 {
                // The number is the payload's first word.
                enqueue(child(1), lhs, rhs);
            } else if kind == Layout::Option as u32 || kind == Layout::BoxedOption as u32 {
                if a == 0 || b == 0 {
                    if a != b {
                        return 0;
                    }
                } else if kind == Layout::BoxedOption as u32 {
                    enqueue(child(1), lhs, rhs);
                } else {
                    pending.push((child(1), a, b));
                }
            } else if kind == Layout::Result as u32 {
                if *lhs != *rhs {
                    return 0;
                }
                enqueue(child(1 + *lhs as usize), lhs.add(1), rhs.add(1));
            } else if kind == Layout::Record as u32 || kind == Layout::Sum as u32 {
                if a == b {
                    continue;
                }
                let (fields, start) = if kind == Layout::Sum as u32 {
                    if *lhs != *rhs {
                        return 0;
                    }
                    (child(2 + *lhs as usize), 1)
                } else {
                    (node, 0)
                };
                for i in 0..*fields.add(1) as usize {
                    let ty = layout.add(*fields.add(2 + i) as usize);
                    enqueue(ty, lhs.add(start + i), rhs.add(start + i));
                }
            } else {
                if kind == Layout::List as u32 {
                    if *lhs != *rhs { return 0; }
                    let xs = corvid_list_slots(a);
                    let ys = corvid_list_slots(b);
                    for i in 0..*lhs as usize {
                        enqueue(child(1), xs.add(i), ys.add(i));
                    }
                } else if kind == Layout::StringMap as u32 {
                    let x = corvid_ordered_map_entries(a);
                    let y = corvid_ordered_map_entries(b);
                    if *x != *y { return 0; }
                    let len = 2 * *x as usize;
                    let xs = x.add(1);
                    let ys = y.add(1);
                    if a == b {
                        continue;
                    }
                    // Keys held as a text scalar compare by value, so the
                    // entries are matched with the type's own comparison.
                    let key_kind = corvid_ordered_map_key_kind(a);
                    if key_kind != Layout::String as i64 {
                        for i in (0..len).step_by(2) {
                            let key = *xs.add(i);
                            let found = (0..len).step_by(2).find(|&j| corvid_map_keys_equal(key_kind, key, *ys.add(j)) != 0);
                            let Some(j) = found else { return 0 };
                            enqueue(child(1), xs.add(i + 1), ys.add(j + 1));
                        }
                        continue;
                    }
                    let mut by_key = HashMap::with_capacity(len / 2);
                    for i in (0..len).step_by(2) {
                        let key = &*ys.add(i).cast::<crate::abi::CorvidString>();
                        by_key.insert(key.as_str(), ys.add(i + 1));
                    }
                    for i in (0..len).step_by(2) {
                        let key = &*xs.add(i).cast::<crate::abi::CorvidString>();
                        let Some(&value) = by_key.get(key.as_str()) else {
                            return 0;
                        };
                        enqueue(child(1), xs.add(i + 1), value);
                    }
                } else {
                    unreachable!("invalid comparison layout");
                }
            }
        }
    }
    1
}

/// A value's hash that agrees with [`corvid_structural_eq`]: two values it
/// calls equal hash alike, so a hash table keyed by it finds a value with
/// one lookup and then confirms it with `==`. Two values with the same hash
/// may still differ; the confirming `==` tells them apart.
///
/// It walks the value as the comparison does, node by node:
/// - `0.0` and `-0.0` hash alike, since they are equal. A `NaN` equals
///   nothing, so its hash does not matter.
/// - A text-held scalar hashes by its value, as its own comparison reads it
///   (`1.0` and `1.00` alike). `Bytes`, `Secret` and `Tensor` compare in
///   constant time or by their whole contents, so they hash by their kind
///   alone and never by what they hold.
/// - A map's entries are compared in any order, so a map hashes by its
///   length.
/// - Equal values walk alike, so stopping after a fixed number of nodes
///   keeps the rule and bounds the cost of a deep key.
///
/// # Safety
/// The value must be live and match the compiler-emitted layout, as for
/// [`corvid_structural_eq`].
pub(super) unsafe fn structural_hash(layout: *const u32, value: u64, state: &mut dyn std::hash::Hasher) {
    const MOST_NODES: usize = 256;
    let mut pending = vec![(layout, value)];
    let mut walked = 0;
    while let Some((node, a)) = pending.pop() {
        walked += 1;
        if walked > MOST_NODES {
            return;
        }
        // SAFETY: as for `corvid_structural_eq`, every node is in the
        // compiler-emitted table and only the value's own parts are read.
        unsafe {
            let kind = *node;
            state.write_u32(kind);
            if kind == Layout::Float as u32 {
                let number = f64::from_bits(a);
                state.write_u64(if number == 0.0 { 0 } else { a });
                continue;
            }
            if kind == Layout::Int as u32 || kind == Layout::Bool as u32 || kind == Layout::Identity as u32 {
                state.write_u64(a);
                continue;
            }
            if kind == Layout::String as u32 {
                state.write(super::native_scalar::slot_string(a).as_str().as_bytes());
                continue;
            }
            if text_scalar_equality(kind).is_some() {
                text_scalar_hash(kind, a, state);
                continue;
            }
            let child = |index: usize| layout.add(*node.add(index) as usize);
            let slots = a as *const u64;
            let mut walk = |ty: *const u32, slot: *const u64| pending.push((ty, read_slot(ty, slot)));
            if kind == Layout::GroundedNumber as u32 {
                walk(child(1), slots);
            } else if kind == Layout::Option as u32 || kind == Layout::BoxedOption as u32 {
                state.write_u8(u8::from(a != 0));
                if a == 0 {
                    continue;
                }
                if kind == Layout::BoxedOption as u32 {
                    walk(child(1), slots);
                } else {
                    pending.push((child(1), a));
                }
            } else if kind == Layout::Result as u32 {
                state.write_u64(*slots);
                walk(child(1 + *slots as usize), slots.add(1));
            } else if kind == Layout::Record as u32 || kind == Layout::Sum as u32 {
                let (fields, start) = if kind == Layout::Sum as u32 {
                    state.write_u64(*slots);
                    (child(2 + *slots as usize), 1)
                } else {
                    (node, 0)
                };
                for i in 0..*fields.add(1) as usize {
                    walk(layout.add(*fields.add(2 + i) as usize), slots.add(start + i));
                }
            } else if kind == Layout::List as u32 {
                state.write_u64(*slots);
                let items = corvid_list_slots(a);
                for i in 0..*slots as usize {
                    walk(child(1), items.add(i));
                }
            } else if kind == Layout::StringMap as u32 {
                state.write_u64(*corvid_ordered_map_entries(a));
            } else {
                unreachable!("invalid comparison layout");
            }
        }
    }
}

/// A text-held scalar's hash, as [`text_scalar_equality`] compares it.
///
/// # Safety
/// `slot` must be a live native value of `kind`.
unsafe fn text_scalar_hash(kind: u32, slot: u64, state: &mut dyn std::hash::Hasher) {
    use super::time::TimeSlot;
    // SAFETY: each arm hands the slot, a live value of `kind` as the caller
    // promises, to that kind's own hash.
    unsafe {
        match kind {
            k if k == Layout::Decimal as u32 => super::decimal::slot_hash(slot, state),
            k if k == Layout::Duration as u32 => super::time::time_slot_hash(TimeSlot::Duration, slot, state),
            k if k == Layout::Instant as u32 => super::time::time_slot_hash(TimeSlot::Instant, slot, state),
            k if k == Layout::TimeZone as u32 => super::time::time_slot_hash(TimeSlot::TimeZone, slot, state),
            k if k == Layout::ZonedTime as u32 => super::time::time_slot_hash(TimeSlot::ZonedTime, slot, state),
            k if k == Layout::Currency as u32 => super::currency::currency_or_locale_slot_hash(true, slot, state),
            k if k == Layout::Locale as u32 => super::currency::currency_or_locale_slot_hash(false, slot, state),
            // Compared in constant time or by their whole contents: the kind
            // alone, already written.
            _ => {}
        }
    }
}

/// `list.contains(value)`: whether an element of `list` equals `value`, each
/// compared as `==` compares two values of the element's type (`layout`).
///
/// # Safety
/// `list` must be a live native list whose elements match `layout`, and
/// `value` a live native value of that type, as a list slot holds it.
#[no_mangle]
pub unsafe extern "C" fn corvid_list_contains(layout: *const u32, list: u64, value: u64) -> u8 {
    // SAFETY: a live native list's payload begins with its length.
    let length = unsafe { *(list as *const i64) }.max(0) as usize;
    // SAFETY: `list` is a live native list.
    let slots = unsafe { corvid_list_slots(list) };
    for index in 0..length {
        // SAFETY: `index` is below the list's length, and its slots hold
        // values of `layout`'s type.
        let element = unsafe { read_slot(layout, slots.add(index)) };
        // SAFETY: the element and `value` are live values of `layout`'s
        // type, which is a node of the compiler's table.
        if unsafe { corvid_structural_eq(layout, element, value) } != 0 {
            return 1;
        }
    }
    0
}
