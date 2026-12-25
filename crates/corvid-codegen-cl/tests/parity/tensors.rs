//! Tensors on the native tier (native local models NL-1). Native code holds
//! a tensor as the runtime's object, and the runtime builds, reads,
//! compares, prints and writes it with the interpreter's own code
//! (`corvid_models::TensorValue`), so both tiers must agree on every
//! answer and every refusal.

use super::scalar_harness::{assert_parity_stop, assert_parity_text};

#[test]
fn tensors_are_built_read_and_compared_as_the_interpreter_does() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    t = Tensor.float32([1.5, 2.5, 3.0, 4.0], [2, 2])
    same = t == Tensor.float32([1.5, 2.5, 3.0, 4.0], [2, 2])
    other = t != Tensor.float32([1.5, 2.5, 3.0, 4.5], [2, 2])
    flags = Tensor.bool([true, false], [2])
    small = Tensor.int32([7, -7], [2])
    empty = Tensor.int64([], [0])
    return t.shape().to_json() + "|" + t.to_list().to_json() + "|" + same.to_string() + other.to_string() + "|" + flags.to_list().to_json() + "|" + small.to_list().to_json() + "|" + empty.shape().to_json()
"#,
    );
    assert_eq!(out, "[2,2]|[1.5,2.5,3.0,4.0]|truetrue|[true,false]|[7,-7]|[0]");
}

#[test]
fn a_returned_tensor_prints_and_a_record_writes_its_json_form() {
    let printed = assert_parity_text(
        r#"
agent main() -> Tensor<Int64, [n]>:
    return Tensor.int64([9007199254740993, 2], [2])
"#,
    );
    assert_eq!(printed, "Tensor<Int64, [2]> [9007199254740993, 2]");
    let json = assert_parity_text(
        r#"
type Reading:
    label: String
    values: Tensor<Float32, [n, 2]>

agent main() -> Reading:
    return Reading("r", Tensor.float32([1.5, 2.0], [1, 2]))
"#,
    );
    assert_eq!(json, r#"{"label":"r","values":{"data":[1.5,2.0],"element":"Float32","shape":[1,2]}}"#);
}

#[test]
fn tensors_live_in_lists_and_records_and_are_freed() {
    // The harness's leak detector fails the test if a tensor outlives the
    // program.
    let out = assert_parity_text(
        r#"
type Pair:
    left: Tensor<Float64, [2]>
    right: Tensor<Float64, [2]>

agent main() -> String:
    pair = Pair(Tensor.float64([1.0, 2.0], [2]), Tensor.float64([3.0, 4.0], [2]))
    all = [pair.left, pair.right, pair.left]
    return all[2].to_list().to_json() + (all[0] == all[2]).to_string() + (pair == Pair(pair.left, pair.right)).to_string()
"#,
    );
    assert_eq!(out, "[1.0,2.0]truetrue");
}

#[test]
fn a_constructor_that_breaks_its_rules_stops_both_tiers_with_one_message() {
    assert_parity_stop(
        r#"
agent main() -> Tensor<Int32, [n]>:
    return Tensor.int32([1, 4000000000], [2])
"#,
        "4000000000 does not fit in an Int32 tensor",
    );
    assert_parity_stop(
        r#"
agent main() -> Tensor<Float64, [n]>:
    return Tensor.float64([1.0, 2.0, 3.0], [2])
"#,
        "a tensor of shape [2] holds 2 elements, but 3 were given",
    );
    assert_parity_stop(
        r#"
agent main() -> Tensor<Float64, [n]>:
    return Tensor.float64([], [-1])
"#,
        "a tensor dimension cannot be negative, but one is -1",
    );
}

/// A `Float` too large for a `Float32` stops both tiers, as `Float`
/// arithmetic that overflows does; it never becomes an infinity. One too
/// small rounds to `0.0`, as in other languages.
#[test]
fn a_float_past_the_largest_float32_stops_and_a_tiny_one_rounds_to_zero() {
    assert_parity_stop(
        r#"
agent main() -> Tensor<Float32, [n]>:
    big = 1e39
    return Tensor.float32([1.0, big], [2])
"#,
        "Float overflow: `1e39` does not fit in a Float32 (the largest is 3.4028235e38)",
    );
    assert_parity_stop(
        r#"
agent main() -> Tensor<Float32, [n]>:
    big = 0.0 - 1e39
    return Tensor.float32([big], [1])
"#,
        "Float overflow: `-1e39` does not fit in a Float32 (the largest is 3.4028235e38)",
    );
    let out = assert_parity_text(
        r#"
agent main() -> String:
    t = Tensor.float32([3.0e38, 1e-50, 0.0 - 3.0e38], [3])
    values = t.to_list()
    return (values[0] > 2.9e38).to_string() + "|" + values[1].to_string() + "|" + (values[2] < 0.0 - 2.9e38).to_string()
"#,
    );
    assert_eq!(out, "true|0.0|true");
}
