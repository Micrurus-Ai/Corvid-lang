//! A compound assignment to a record's field runs its right side before it
//! reads the field, on both engines, so an agent the right side calls may
//! change the same record and the sum sees that change.

use super::scalar_harness::assert_parity_text;

/// `bump` sets the amount through its parameter, which is the caller's
/// record, then answers 1. The field is read after it: 20 + 1, not 10 + 1.
#[test]
fn a_field_is_read_after_the_right_side_of_its_compound_assignment() {
    let out = assert_parity_text(
        "type Bill:\n    amount: Decimal\n    note: String\n\nagent bump(b: Bill) -> Decimal:\n    b.amount = 20.00\n    b.note = b.note + \"!\"\n    return 1.00\n\nagent main() -> String:\n    bill = Bill { amount: 10.00, note: \"n\" + \"\" }\n    bill.amount += bump(bill)\n    bill.amount += 0.50\n    return bill.amount.to_string() + \" \" + bill.note\n",
    );
    assert_eq!(out, "21.50 n!");
}
