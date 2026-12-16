use super::{assert_parity, assert_parity_bool};

#[test]
fn list_literal_sum_via_for() {
    assert_parity(
        "\
agent main() -> Int:
    total = 0
    for x in [1, 2, 3, 4, 5]:
        total = total + x
    return total
",
        15,
    );
}

#[test]
fn for_with_break_exits_early() {
    assert_parity(
        "\
agent main() -> Int:
    total = 0
    for x in [1, 2, 3, 4, 5]:
        if x == 3:
            break
        total = total + x
    return total
",
        3,
    );
}

#[test]
fn for_with_continue_skips_element() {
    assert_parity(
        "\
agent main() -> Int:
    total = 0
    for x in [1, 2, 3, 4, 5]:
        if x == 3:
            continue
        total = total + x
    return total
",
        12,
    );
}

#[test]
fn list_subscript_access() {
    assert_parity(
        "\
agent main() -> Int:
    xs = [10, 20, 30]
    return xs[1]
",
        20,
    );
}

#[test]
fn list_of_strings_destructor_releases_elements() {
    assert_parity_bool(
        "\
agent main() -> Bool:
    xs = [\"a\", \"b\", \"c\"]
    return xs[1] == \"b\"
",
        true,
    );
}

#[test]
fn list_of_heap_strings_exercises_real_releases() {
    assert_parity_bool(
        "\
agent main() -> Bool:
    xs = [\"hi \" + \"a\", \"hi \" + \"b\", \"hi \" + \"c\"]
    return xs[2] == \"hi c\"
",
        true,
    );
}

#[test]
fn nested_list_subscript_two_deep() {
    assert_parity(
        "\
agent main() -> Int:
    rows = [[1, 2], [3, 4], [5, 6]]
    return rows[1][0]
",
        3,
    );
}

#[test]
fn empty_list_for_loop_runs_zero_iterations() {
    assert_parity(
        "\
agent main() -> Int:
    total = 0
    for x in [0, 0, 0, 0]:
        total = total + 1
    return total
",
        4,
    );
    assert_parity(
        "\
agent main() -> Int:
    total = 99
    for x in [1]:
        total = total - 1
    return total
",
        98,
    );
}

#[test]
fn ordered_map_snapshots_survive_growth_and_replacement() {
    super::assert_parity_bool_without_tools(include_str!("string_map_iteration.cor"), true);
}

#[test]
fn typed_string_map() {
    super::assert_parity_bool_without_tools(include_str!("string_map.cor"), true);
}

#[test]
fn typed_map_records() {
    super::assert_parity_bool_without_tools(include_str!("map_records.cor"), true);
}

#[test]
fn typed_map_nested() {
    super::assert_parity_bool_without_tools(include_str!("map_nested.cor"), true);
}

#[test]
fn typed_map_counters() {
    super::assert_parity_bool_without_tools(include_str!("map_counters.cor"), true);
}

#[test]
fn typed_map_reference_values() {
    super::assert_parity_bool_without_tools(include_str!("map_reference_values.cor"), true);
}

#[test]
fn list_updates_preserve_aliases_and_evaluate_operands_once() {
    super::assert_parity_bool_without_tools(include_str!("list_updates.cor"), true);
}

#[test]
fn record_updates_preserve_aliases_and_evaluate_operands_once() {
    super::assert_parity_bool_without_tools(include_str!("record_updates.cor"), true);
}

#[test]
fn nested_loops_and_short_circuit_preserve_control_flow() {
    super::assert_parity_bool_without_tools(include_str!("control_flow_updates.cor"), true);
}

/// A lambda that holds a list and passes it to an agent on every call still
/// holds it on the next call, and the list is whole afterwards.
#[test]
fn a_lambda_that_passes_a_held_list_to_an_agent_keeps_it() {
    super::assert_parity(
        "agent pick(n: Int, xs: List<Int>) -> Int:\n    return xs[0] + n\n\n\
         agent main() -> Int:\n    xs = [10, 20]\n    out = [1, 2, 3].map(fn (n) -> pick(n, xs))\n    return out[0] + out[1] + out[2] + xs.length()\n",
        38,
    );
}

/// The same lambda, made with the list's last use and called twice by the
/// name it was passed under.
#[test]
fn a_lambda_called_twice_by_name_keeps_the_list_it_holds() {
    super::assert_parity(
        "agent pick(n: Int, xs: List<Int>) -> Int:\n    return xs[0] + n\n\n\
         agent apply(f: (Int) -> Int) -> Int:\n    return f(1) + f(2)\n\n\
         agent main() -> Int:\n    xs = [10, 20]\n    return apply(fn (n) -> pick(n, xs))\n",
        23,
    );
}
