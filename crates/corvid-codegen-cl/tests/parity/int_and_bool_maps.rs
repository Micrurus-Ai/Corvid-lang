//! Native maps keyed by an `Int` or a `Bool`. Such a key is held in its
//! slot as its value, never counted, and found by value, as the
//! interpreter's map finds it. Every program runs on both tiers and must
//! answer the same, with each allocation released.

use super::scalar_harness::{assert_parity_stop, assert_parity_text};

#[test]
fn an_int_keyed_map_is_built_read_and_changed() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    by_hour: Map<Int, Int> = {9: 3, 14: 5}
    by_hour[17] = 2
    by_hour[9] += 4
    by_hour[14] = by_hour[14].unwrap_or(0) + 1
    found = match by_hour.get(14):
        Some(n) -> n.to_string()
        None -> "missing"
    hours = ""
    for hour in by_hour.keys():
        hours = hours + hour.to_string() + ";"
    total = 0
    for n in by_hour.values():
        total = total + n
    return found + " " + by_hour.contains_key(17).to_string() + " " + by_hour.contains_key(8).to_string() + " " + by_hour.length().to_string() + " " + hours + " " + total.to_string()
"#,
    );
    assert_eq!(out, "6 true false 3 9;14;17; 15");
}

#[test]
fn an_int_keyed_map_holds_text_and_records() {
    let out = assert_parity_text(
        r#"
type Slot:
    label: String
    seats: Int

agent main() -> String:
    names: Map<Int, String> = {1: "one"}
    names[2] = "t" + "wo"
    names[1] = "uno"
    slots: Map<Int, Slot> = {}
    slots[10] = Slot("morning", 4)
    slots[20] = Slot("evening", 2)
    seats = 0
    for slot in slots.values():
        seats = seats + slot.seats
    said = ""
    for name in names.values():
        said = said + name + ","
    return said + " " + seats.to_string()
"#,
    );
    assert_eq!(out, "uno,two, 6");
}

#[test]
fn a_bool_keyed_map_counts_by_a_flag() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    open: Map<Bool, Int> = {}
    for urgent in [true, false, true, true]:
        if open.contains_key(urgent):
            open[urgent] += 1
        else:
            open[urgent] = 1
    labels: Map<Bool, String> = {true: "urgent", false: "later"}
    said = ""
    for flag in open.keys():
        said = said + flag.to_string() + "=" + open[flag].unwrap_or(0).to_string() + ";"
    return said + " " + labels[false].unwrap_or("none")
"#,
    );
    assert_eq!(out, "true=3;false=1; later");
}

#[test]
fn int_and_bool_keyed_maps_compare_by_their_entries() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    a: Map<Int, String> = {1: "x", 2: "y"}
    b: Map<Int, String> = {2: "y", 1: "x"}
    c: Map<Int, String> = {1: "x", 3: "y"}
    d: Map<Bool, Int> = {true: 1}
    e: Map<Bool, Int> = {true: 1}
    return (a == b).to_string() + " " + (a == c).to_string() + " " + (d == e).to_string()
"#,
    );
    assert_eq!(out, "true false true");
}

#[test]
fn an_int_keyed_map_is_written_out_as_its_pairs() {
    let out = assert_parity_text(
        r#"
agent main() -> Map<Int, String>:
    names: Map<Int, String> = {3: "c"}
    names[1] = "a"
    return names
"#,
    );
    assert_eq!(out, r#"[[3,"c"],[1,"a"]]"#);
}

#[test]
fn a_bool_keyed_map_is_written_out_as_its_pairs() {
    let out = assert_parity_text(
        r#"
agent main() -> Map<Bool, Int>:
    return {false: 2, true: 5}
"#,
    );
    assert_eq!(out, "[[false,2],[true,5]]");
}

/// Growing a value under a key the map lacks stops both engines with one
/// sentence, the key shown as the program shows a value: an `Int` bare,
/// text in double quotes.
#[test]
fn a_missing_key_in_a_compound_assignment_stops_both_engines_with_one_sentence() {
    assert_parity_stop(
        "agent main() -> Int:\n    by_hour: Map<Int, Int> = {9: 3}\n    by_hour[7] += 1\n    return 0\n",
        "the map has no key 7 to change: set it first, with `map[key] = value`",
    );
    assert_parity_stop(
        "agent main() -> Int:\n    counts = {\"ana\": 1}\n    counts[\"c\\\"y\"] += 1\n    return 0\n",
        "the map has no key \"c\\\"y\" to change: set it first, with `map[key] = value`",
    );
}
