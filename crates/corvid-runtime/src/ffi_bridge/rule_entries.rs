//! The program's calc rules, as compiled entries the runtime can run on a
//! value it decodes (`docs/proposals/calc-refinements.md`, "Native code,
//! in detail", step b).
//!
//! A built program registers a table of `(definition, entry)` pairs when it
//! starts. Each entry takes a field's value as a record holds it, 64 bits,
//! and answers 1 when the rule admits it. [`admits`] runs one under the
//! rule's budget, as compiled code runs a rule where a value is built.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::HashMap;
use std::sync::RwLock;

/// A rule's compiled entry: the value's bits in, 1 or 0 out.
type Entry = unsafe extern "C" fn(i64) -> i64;

static RULES: RwLock<Option<HashMap<u32, Entry>>> = RwLock::new(None);

/// Register the program's rules: `count` pairs of a calc's definition and
/// its entry, at `table`.
///
/// # Safety
/// `table` must hold `count` pairs of 64-bit words, each a definition and
/// the address of an entry the compiler wrote.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_rules(table: *const i64, count: i64) {
    let mut rules = HashMap::new();
    for index in 0..usize::try_from(count).unwrap_or(0) {
        // SAFETY: `index` is below `count`, and the caller promises `count`
        // pairs of words at `table`.
        let (calc, entry) = unsafe { (table.add(index * 2).read(), table.add(index * 2 + 1).read()) };
        let Ok(calc) = u32::try_from(calc) else { continue };
        // SAFETY: the caller promises the word is the address of an entry
        // the compiler wrote, a function of one word to one word.
        let entry: Entry = unsafe { std::mem::transmute::<i64, Entry>(entry) };
        rules.insert(calc, entry);
    }
    *RULES.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(rules);
}

/// Whether the rule whose calc is `calc` admits `bits`, the value at
/// `slot` (`Order.sku`), run under the rule's budget. `None` when the
/// program registered no entry for it: a rule that cannot run, which the
/// caller refuses, never passes.
///
/// # Safety
/// `bits` must be a live value of the type the rule is written on, as the
/// compiled entry reads it.
pub(crate) unsafe fn admits(calc: u32, slot: &str, rule: &str, bits: i64) -> Option<bool> {
    let entry = *RULES.read().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref()?.get(&calc)?;
    super::rule_budget::begin(slot.to_string(), rule.to_string());
    // SAFETY: the entry was registered by `corvid_register_rules`, whose
    // caller promised a compiled rule entry, and this function's caller
    // promises `bits` is a live value of the type the rule is written on.
    let admitted = unsafe { entry(bits) } != 0;
    super::rule_budget::corvid_rule_end();
    Some(admitted)
}
