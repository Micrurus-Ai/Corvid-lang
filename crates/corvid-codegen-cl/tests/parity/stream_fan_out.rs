//! Stream fan-out (`split_by`, `merge`, `ordered_by`) in native code. Each
//! program runs on the interpreter and as a built binary with its
//! allocations counted. Items carry a number, and the program writes the
//! numbers it reads as digits of one whole number, with 9 between groups,
//! so the result shows every group and the order of every item. A source
//! that fails partway is held in `outages.rs`, where the failing tool is.

use super::assert_parity;

const EVENTS: &str = "\
type Event:
    kind: String
    size: Float
    n: Int

agent events() -> Stream<Event>:
    yield Event(\"bug\", 0.0, 1)
    yield Event(\"feature\", -0.0, 2)
    yield Event(\"bug\", 1.5, 3)
    yield Event(\"feature\", 0.0, 4)
    yield Event(\"chore\", 1.5, 5)

";

fn with_events(main: &str) -> String {
    format!("{EVENTS}{main}")
}

/// Groups in the order their first item arrived, each in arrival order.
#[test]
fn a_stream_splits_into_groups_in_arrival_order() {
    assert_parity(
        &with_events(
            "agent main() -> Int:\n    written = 0\n    for group in events().split_by(\"kind\"):\n        for event in group:\n            written = written * 10 + event.n\n        written = written * 10 + 9\n    return written\n",
        ),
        13_924_959,
    );
}

/// A `Float` key groups by `==`: `0.0` and `-0.0` are one group.
#[test]
fn a_float_key_groups_by_equality() {
    assert_parity(
        &with_events(
            "agent main() -> Int:\n    groups = events().split_by(\"size\")\n    written = groups.length()\n    for group in groups:\n        for event in group:\n            written = written * 10 + event.n\n        written = written * 10 + 9\n    return written\n",
        ),
        21_249_359,
    );
}

/// A merge reads each group to its end in turn, and so does a merge
/// ordered `fifo`.
#[test]
fn a_merge_takes_each_stream_in_turn() {
    assert_parity(
        &with_events(
            "agent main() -> Int:\n    written = 0\n    for event in merge(events().split_by(\"kind\")):\n        written = written * 10 + event.n\n    for event in merge(events().split_by(\"kind\")).ordered_by(\"fifo\"):\n        written = written * 10 + event.n\n    return written\n",
        ),
        1_324_513_245,
    );
}

/// A fair merge takes one item from each stream that has one, in turn.
#[test]
fn a_fair_merge_takes_one_item_from_each_stream_in_turn() {
    assert_parity(
        &with_events(
            "agent main() -> Int:\n    written = 0\n    for event in merge(events().split_by(\"kind\")).ordered_by(\"fair_round_robin\"):\n        written = written * 10 + event.n\n    return written\n",
        ),
        12_534,
    );
}

/// A stream that is not a merge, ordered `fifo` or `fair_round_robin`, is
/// the stream as it was.
#[test]
fn ordering_a_single_stream_without_sorting_leaves_it_as_it_was() {
    assert_parity(
        &with_events(
            "agent main() -> Int:\n    written = 0\n    for event in events().ordered_by(\"fifo\"):\n        written = written * 10 + event.n\n    for event in events().ordered_by(\"fair_round_robin\"):\n        written = written * 10 + event.n\n    return written\n",
        ),
        1_234_512_345,
    );
}

/// A sorted stream of whole numbers, alone and merged, in the order
/// `list.sort()` gives, repeats kept.
#[test]
fn a_sorted_stream_is_in_list_order() {
    assert_parity(
        "agent numbers() -> Stream<Int>:\n    yield 3\n    yield 1\n    yield 2\n    yield 1\n\nagent main() -> Int:\n    written = 0\n    for n in numbers().ordered_by(\"sorted\"):\n        written = written * 10 + n\n    for n in merge([numbers(), numbers()]).ordered_by(\"sorted\"):\n        written = written * 10 + n\n    return written\n",
        112_311_112_233,
    );
}

/// A sorted stream of text sorts by bytes, capitals first; of decimals,
/// `-0.0` before `0.0`.
#[test]
fn a_sorted_stream_of_text_or_decimals_is_in_list_order() {
    assert_parity(
        "agent words() -> Stream<String>:\n    yield \"b\"\n    yield \"B\"\n    yield \"ab\"\n    yield \"a\"\n\nagent sizes() -> Stream<Float>:\n    yield 2.5\n    yield 0.0\n    yield -0.0\n\nagent main() -> Int:\n    written = \"\"\n    for w in words().ordered_by(\"sorted\"):\n        written = written + w + \" \"\n    for s in sizes().ordered_by(\"sorted\"):\n        written = written + s.to_string() + \" \"\n    if written == \"B a ab b -0.0 0.0 2.5 \":\n        return 1\n    return 0\n",
        1,
    );
}

/// A merge of a stream with no items is a stream of nothing.
#[test]
fn a_merge_of_a_stream_with_no_items_has_no_items() {
    assert_parity(
        "agent none() -> Stream<Int>:\n    if false:\n        yield 1\n\nagent main() -> Int:\n    written = 7\n    for n in merge([none()]).ordered_by(\"fair_round_robin\"):\n        written = written * 10 + n\n    return written\n",
        7,
    );
}

/// A stream held in a name is given to the fan-out, which takes it.
#[test]
fn a_stream_held_in_a_name_is_taken_by_the_fan_out() {
    assert_parity(
        &with_events(
            "agent numbers() -> Stream<Int>:\n    yield 2\n    yield 1\n\nagent main() -> Int:\n    source = events()\n    written = 0\n    for group in source.split_by(\"kind\"):\n        for event in group:\n            written = written * 10 + event.n\n    held = numbers()\n    for n in held.ordered_by(\"sorted\"):\n        written = written * 10 + n\n    return written\n",
        ),
        1_324_512,
    );
}
