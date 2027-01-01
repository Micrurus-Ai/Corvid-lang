use super::{assert_parity, assert_parity_bool};

#[test]
fn string_literal_equality_is_true() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return \"hello\" == \"hello\"\n",
        true,
    );
}

#[test]
fn string_literal_inequality_is_false() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return \"hello\" == \"world\"\n",
        false,
    );
}

#[test]
fn string_concat_then_compare() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return \"hi \" + \"there\" == \"hi there\"\n",
        true,
    );
}

#[test]
fn empty_string_concat_is_identity() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return \"\" + \"x\" == \"x\"\n",
        true,
    );
    assert_parity_bool(
        "agent f() -> Bool:\n    return \"x\" + \"\" == \"x\"\n",
        true,
    );
}

#[test]
fn string_not_equal_operator() {
    assert_parity_bool(
        "agent f() -> Bool:\n    return \"hello\" != \"world\"\n",
        true,
    );
    assert_parity_bool(
        "agent f() -> Bool:\n    return \"hello\" != \"hello\"\n",
        false,
    );
}

#[test]
fn string_ordering_lexicographic() {
    assert_parity_bool("agent f() -> Bool:\n    return \"abc\" < \"abd\"\n", true);
    assert_parity_bool("agent f() -> Bool:\n    return \"abc\" <= \"abc\"\n", true);
    assert_parity_bool("agent f() -> Bool:\n    return \"abd\" > \"abc\"\n", true);
    assert_parity_bool("agent f() -> Bool:\n    return \"abc\" >= \"abc\"\n", true);
}

#[test]
fn string_in_local_binding_then_concat_then_compare() {
    assert_parity_bool(
        "\
agent f() -> Bool:
    s = \"foo\"
    s = s + \"bar\"
    return s == \"foobar\"
",
        true,
    );
}

#[test]
fn string_for_loop_counts_utf8_chars() {
    assert_parity(
        "\
agent f() -> Int:
    total = 0
    for c in \"aé🙂\":
        total = total + 1
    return total
",
        3,
    );
}

#[test]
fn string_for_loop_rebinds_and_uses_chars() {
    assert_parity(
        "\
agent f() -> Int:
    total = 0
    for c in \"ab🙂\":
        if c == \"🙂\":
            total = total + 10
        else:
            total = total + 1
    return total
",
        12,
    );
}

/// `join` on a list of strings runs natively as on the interpreter: the
/// pieces with the separator between them, and nothing else.
#[test]
fn a_list_of_strings_joins_with_its_separator() {
    assert_parity_bool(
        "agent f() -> Bool:\n    parts = [\"a\", \"b\", \"c\"]\n    return parts.join(\", \") == \"a, b, c\"\n",
        true,
    );
    // No separator, one piece, no pieces, and a separator of several bytes.
    assert_parity_bool("agent f() -> Bool:\n    return [\"a\", \"b\"].join(\"\") == \"ab\"\n", true);
    assert_parity_bool("agent f() -> Bool:\n    return [\"only\"].join(\"-\") == \"only\"\n", true);
    assert_parity_bool(
        "agent f() -> Bool:\n    none = \"\".split(\"x\")\n    return \"x\".split(\"x\").join(\"é\") == \"é\" and none.join(\",\") == \"\"\n",
        true,
    );
    // A list built at run time, joined twice: the list is still whole.
    assert_parity_bool(
        "agent f() -> Bool:\n    words = \"one two three\".split(\" \")\n    return words.join(\"+\") + \"|\" + words.join(\"\") == \"one+two+three|onetwothree\"\n",
        true,
    );
}

/// A character written by its number is that character when the program
/// runs: one nobody can see, one outside the first 65,536, and the first
/// of all, which ends a C string.
#[test]
fn a_character_written_by_its_number_is_the_same_on_both_engines() {
    let said = super::scalar_harness::assert_parity_text(
        r#"agent main() -> String:
    money = "12\u{a0}345,60\u{a0}zł"
    bread = """a\u{1F35E}b"""
    nul = "a\u{0}b"
    return money + "|" + bread + "|" + bread.length().to_string() + "|" + nul.length().to_string() + "|" + (nul == "a\0b").to_string()
"#,
    );
    assert_eq!(said, "12\u{a0}345,60\u{a0}zł|a\u{1F35E}b|3|3|true");
}
