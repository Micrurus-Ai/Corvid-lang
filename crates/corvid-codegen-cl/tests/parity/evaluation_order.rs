//! Parity for behaviours the suite did not hold yet: parsing an integer
//! from text, `match` arms on a `Result` that compute with or append the
//! payload, `first()` on lists of each scalar, a list grown through an
//! alias, and the order a string map's key and value are evaluated in
//! when assigned. Each program runs on the interpreter and as a native
//! binary and must answer the same.
//!
//! These came from the 2026-11-21 workspace snapshot, whose native code
//! for them was rebuilt on `main` another way; the programs were kept as
//! the check that the rebuilt code behaves the same.

use super::assert_parity_bool_without_tools;

#[test]
fn string_parse_int_preserves_values_and_errors() {
    assert_parity_bool_without_tools(r#"
agent number(text: String) -> Int:
    return match text.parse_int():
        Ok(n) -> n
        Err(_) -> 0

agent error_message(text: String) -> String:
    return match text.parse_int():
        Ok(_) -> ""
        Err(message) -> message

agent main() -> Bool:
    spaced = number(" +41 ") == 41
    high = number("9223372036854775807") == 9223372036854775807
    low = number("-9223372036854775808") == -9223372036854775807 - 1
    invalid = " bad" + " input "
    exact_error = error_message(invalid) == "not an integer: ` bad input `"
    overflow = error_message("9223372036854775808") == "not an integer: `9223372036854775808`"
    underflow = error_message("-9223372036854775809") == "not an integer: `-9223372036854775809`"
    empty = error_message("") == "not an integer: ``"
    temporary = match ("-" + "12").parse_int():
        Ok(n) -> n
        Err(_) -> 0
    bounds = spaced and high and low
    errors = exact_error and overflow and underflow and empty
    return bounds and errors and temporary == -12
"#, true);
}

#[test]
fn parses_collections_in_input_order() {
    assert_parity_bool_without_tools(include_str!("parse_numbers.cor"), true);
}

#[test]
fn nested_match_calls_transform_numbers_before_append() {
    assert_parity_bool_without_tools(r#"
agent normalize(number: Int) -> Int:
    if number < 0:
        return -number
    return number

agent record_number(numbers: List<Int>, number: Int) -> Nothing:
    numbers.append(number)

agent main() -> Bool:
    numbers: List<Int> = []
    errors: List<String> = []
    for text in ["-3", "invalid", "2"]:
        match text.parse_int():
            Ok(number) -> record_number(numbers, normalize(number))
            Err(_) -> errors.append(text)
    return numbers.length() == 2 and numbers[0] == 3 and numbers[1] == 2 and errors.length() == 1
"#, true);
}

#[test]
fn result_match_computes_with_scalar_payloads() {
    assert_parity_bool_without_tools(r#"
agent quantity(valid: Bool) -> Result<Int, Float>:
    if valid:
        return Ok(4)
    return Err(2.5)

agent score(value: Result<Int, Float>, offset: Int) -> Float:
    return match value:
        Err(scale) -> scale * 2.0
        Ok(count) -> (count + offset) * 0.5

agent increment(value: Result<Int, Float>) -> Int:
    return match value:
        Ok(count) -> count + 1
        _ -> 0

agent main() -> Bool:
    good = quantity(true)
    bad = quantity(false)
    safe = match good:
        Ok(n) -> n > 0 or 1 / (n - n) > 0
        _ -> false
    increments = increment(good) == 5 and increment(bad) == 0
    scores = score(good, 2) == 3.0 and score(bad, 2) == 5.0
    return safe and increments and scores
"#, true);
}

#[test]
fn result_match_extracts_selected_payload_or_default() {
    assert_parity_bool_without_tools(r#"
agent choose_value(good: Bool) -> Result<String, String>:
    if good:
        return Ok("ready")
    return Err("missing")

agent extract(value: Result<String, String>) -> String:
    return match value:
        Err(message) -> message
        Ok(text) -> text

agent main() -> Bool:
    value = choose_value(true)
    first = extract(value)
    second = match value:
        Ok(text) -> text
        _ -> "fallback"
    fallback = match choose_value(false):
        Ok(text) -> text
        Err(_) -> "fallback"
    return first == "ready" and second == "ready" and fallback == "fallback" and extract(choose_value(false)) == "missing"
"#, true);
}

#[test]
fn result_match_calls_return_values_and_update_captured_lists() {
    assert_parity_bool_without_tools(r#"
agent record(words: List<String>, first: String, second: String) -> String:
    words.append(first)
    return second

agent choose(input: Result<String, String>, words: List<String>, fallback: String) -> String:
    return match input:
        Err(reason) -> record(words, reason, reason)
        _ -> record(words, fallback, "ok")

agent main() -> Bool:
    words: List<String> = []
    fallback = "fall" + "back"
    failure = choose(Err("mis" + "sing"), words, fallback)
    success = choose(Ok("unused"), words, fallback)
    return words.length() == 2 and words[0] == failure and failure == "missing" and words[1] == fallback and success == "ok"
"#, true);
}

#[test]
fn match_appends_borrowed_string_payload_or_capture() {
    assert_parity_bool_without_tools(r#"
agent collect(value: Result<String, String>, words: List<String>, fallback: String) -> Nothing:
    match value:
        Err(reason) -> words.append(reason)
        _ -> words.append(fallback)

agent main() -> Bool:
    words: List<String> = []
    fallback = "fall" + "back"
    collect(Err("mis" + "sing"), words, fallback)
    collect(Ok("unused"), words, fallback)
    return words.length() == 2 and words[0] == "missing" and words[1] == fallback
"#, true);
}

#[test]
fn list_first_matches_wrapped_values() {
    assert_parity_bool_without_tools(r#"
agent integer(items: List<Int>) -> Int:
    return match items.first():
        Some(n) -> n + 1
        _ -> -1

agent flag(items: List<Bool>) -> Bool:
    return match items.first():
        None -> true
        Some(value) -> value

agent decimal(items: List<Float>) -> Float:
    return match items.first():
        Some(value) -> value
        None -> 1.0

agent main() -> Bool:
    ints = integer([0]) == 1 and integer([]) == -1
    flags = flag([]) and not flag([false])
    return ints and flags and decimal([0.0]) == 0.0
"#, true);
}

#[test]
fn append_grows_shared_lists_and_preserves_iteration_order() {
    assert_parity_bool_without_tools(r#"
agent main() -> Bool:
    words: List<String> = []
    alias = words
    word = "co" + "rvid"
    i = 0
    while i < 65:
        words.append(word)
        i = i + 1
    for item in words:
        alias.append(item)
    count = alias.length() == 130 and words.length() == 130
    contents = alias[64] == word and words[129] == word
    numbers: List<Float> = []
    numbers.append(3)
    numbers.append(1.5)
    flags = [false]
    flags.append(true)
    return count and contents and numbers[0] == 3.0 and numbers[1] == 1.5 and flags[1]
"#, true);
}

#[test]
fn string_map_assignment_evaluates_key_then_value_before_updating() {
    assert_parity_bool_without_tools(r#"
agent key(log: List<Int>) -> String:
    log.append(1)
    return "own" + "er"

agent replacement(names: Map<String, String>, log: List<Int>) -> String:
    log.append(2)
    names["extra"] = "inserted"
    return "new"

agent main() -> Bool:
    names = {"owner": "first", "owner": "second"}
    log: List<Int> = []
    names[key(log)] = replacement(names, log)
    same = "sa" + "me"
    names[same] = same
    stored = match names[same]:
        Some(value) -> value
        None -> ""
    updated = match names["owner"]:
        Some(value) -> value
        None -> ""
    ordered = log.length() == 2 and log[0] == 1 and log[1] == 2
    return ordered and stored == same and updated == "new"
"#, true);
}

#[test]
fn string_map_assignment_updates_alias_and_preserves_previous_value() {
    assert_parity_bool_without_tools(include_str!("string_map_assignment.cor"), true);
}

#[test]
fn string_map_brackets_borrow_keys_and_preserve_evaluation_order() {
    assert_parity_bool_without_tools(r#"
agent names(log: List<Int>) -> Map<String, String>:
    log.append(1)
    return {"id": "old", "blank": "", "id": "A" + "da"}

agent key(log: List<Int>) -> String:
    log.append(2)
    return "i" + "d"

agent read(table: Map<String, String>, id: String) -> String:
    return match table[id]:
        Some(value) -> value
        None -> "missing"

agent main() -> Bool:
    log: List<Int> = []
    saved = names(log)[key(log)]
    name = match saved:
        Some(value) -> value
        None -> "missing"
    order = log.length() == 2 and log[0] == 1 and log[1] == 2
    table = names(log)
    absent = "un" + "known"
    blank = read(table, "blank")
    missing = read(table, absent)
    return order and name == "Ada" and blank == "" and missing == "missing"
"#, true);
}

#[test]
fn inline_result_arguments_infer_both_variants() {
    assert_parity_bool_without_tools(r#"
agent next_count(value: Result<Int, String>) -> Int:
    return match value:
        Ok(count) -> count + 1
        Err(_) -> 0

agent scale(value: Result<Bool, Float>) -> Float:
    return match value:
        Err(amount) -> amount * 0.5
        Ok(_) -> 0.0

agent main() -> Bool:
    count = next_count(Ok(41))
    fallback = next_count(Err("missing"))
    scaled = scale(Err(5))
    return count == 42 and fallback == 0 and scaled == 2.5
"#, true);
}
