use corvid_abi::equality::EqualityLayout as Layout;
use std::collections::{HashMap, HashSet};

extern "C" {
    fn corvid_string_eq(a: u64, b: u64) -> i64;
    fn corvid_ordered_map_entries(map: u64) -> *const u64;
    fn corvid_ordered_map_key_kind(map: u64) -> i64;
    fn corvid_list_slots(payload: u64) -> *const u64;
}

// The compiler supplies a static layout matching both live values. Field
// slots are eight bytes apart, but a Bool field initializes only one byte.
pub(super) unsafe fn read_slot(layout: *const u32, slot: *const u64) -> u64 {
    if unsafe { *layout } == Layout::Bool as u32 {
        unsafe { *slot.cast::<u8>() as u64 }
    } else {
        unsafe { *slot }
    }
}

/// How two slots of a text-held scalar compare by value, or `None`
/// when `kind` is not one: `1.0` equals `1.00` (B06), an instant equals
/// itself however its text writes the fraction, and two byte strings
/// compare in constant time (B04).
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
    i64::from(a == b || unsafe { slots_equal(a, b) })
}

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

/// `list.contains(value)`: whether an element of `list` equals `value`, each
/// compared as `==` compares two values of the element's type (`layout`).
///
/// # Safety
/// `list` must be a live native list whose elements match `layout`, and
/// `value` a live native value of that type, as a list slot holds it.
#[no_mangle]
pub unsafe extern "C" fn corvid_list_contains(layout: *const u32, list: u64, value: u64) -> u8 {
    let length = unsafe { *(list as *const i64) }.max(0) as usize;
    let slots = unsafe { corvid_list_slots(list) };
    for index in 0..length {
        let element = unsafe { read_slot(layout, slots.add(index)) };
        if unsafe { corvid_structural_eq(layout, element, value) } != 0 {
            return 1;
        }
    }
    0
}
