//! Native maps of many entries, where a map keeps an index beside its
//! entries to find a key. Each program runs on both engines and must
//! answer the same: every key found, overwritten keys kept in their first
//! place, removed keys gone and the rest in order, and keys that compare
//! equal by value (`1.0` and `1.00`) still one key.

use super::scalar_harness::assert_parity_text;

#[test]
fn a_text_keyed_map_of_thousands_is_built_changed_and_read() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    counts: Map<String, Int> = {}
    for i in range(0, 3000):
        counts["key " + i.to_string()] = i
    for i in range(0, 3000):
        if i % 3 == 0:
            counts["key " + i.to_string()] += 1
    for i in range(0, 3000):
        if i % 5 == 0:
            counts.remove("key " + i.to_string())
    total = 0
    for i in range(0, 3000):
        total = total + counts.get("key " + i.to_string()).unwrap_or(0)
    first = counts.keys().slice(0, 3)
    return counts.length().to_string() + " " + total.to_string() + " " + first[0] + "," + first[1] + "," + first[2] + " " + counts.contains_key("key 10").to_string()
"#,
    );
    assert_eq!(out, "2400 3600800 key 1,key 2,key 3 false");
}

#[test]
fn an_int_keyed_map_of_thousands_finds_every_key() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    squares: Map<Int, Int> = {}
    for i in range(-2000, 2000):
        squares[i * 7] = i * i
    found = 0
    for i in range(-2000, 2000):
        if squares.get(i * 7).unwrap_or(-1) == i * i:
            found = found + 1
    missing = squares.contains_key(3)
    return found.to_string() + " " + squares.length().to_string() + " " + missing.to_string()
"#,
    );
    assert_eq!(out, "4000 4000 false");
}

#[test]
fn decimal_keys_that_compare_equal_stay_one_key_in_a_large_map() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    prices: Map<Decimal, Int> = {}
    for i in range(0, 50):
        prices[i.to_decimal() + 0.5] = i
    prices[3.50] = 100
    prices[49.500] = 200
    removed = prices.remove(10.50).unwrap_or(-1)
    keys = prices.keys()
    return prices.length().to_string() + " " + prices.get(3.5).unwrap_or(-1).to_string() + " " + prices.get(49.5).unwrap_or(-1).to_string() + " " + removed.to_string() + " " + keys[3].to_string() + " " + keys[10].to_string()
"#,
    );
    assert_eq!(out, "49 100 200 10 3.5 11.5");
}
