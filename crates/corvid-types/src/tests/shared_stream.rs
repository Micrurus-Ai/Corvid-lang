//! Two arms of a `parallel:` block that read one stream are told that
//! timing decides which of them gets an item.

use super::check;
use crate::errors::TypeWarningKind;

const STREAMS: &str = "type Held:
    items: Stream<Int>

agent numbers() -> Stream<Int>:
    for n in [1, 2, 3]:
        yield n

agent drain(items: Stream<Int>) -> Int:
    total = 0
    for item in items:
        total = total + item
    return total

agent add(a: Int, b: Int) -> Int:
    return a + b

";

/// The two arms each such warning names.
fn told(body: &str) -> Vec<(String, String)> {
    let src = format!("{STREAMS}agent main() -> Int:\n{body}");
    let checked = check(&src);
    assert!(checked.errors.is_empty(), "{src}\n{:?}", checked.errors);
    checked
        .warnings
        .into_iter()
        .filter_map(|warning| match warning.kind {
            TypeWarningKind::StreamReadByTwoArms { first, second } => Some((first, second)),
            _ => None,
        })
        .collect()
}

#[test]
fn two_arms_that_read_one_stream_are_told_once() {
    let one = "    items = numbers()\n    parallel:\n        a = drain(items)\n        b = drain(items)\n    return a + b\n";
    assert_eq!(told(one), [("a".to_string(), "b".to_string())]);
    let three = "    items = numbers()\n    parallel:\n        a = drain(items)\n        b = drain(items)\n        c = add(drain(items), 1)\n    return a + b + c\n";
    assert_eq!(told(three), [("a".to_string(), "b".to_string())]);
}

/// A second name for the stream, and a field that holds it, are the stream.
#[test]
fn a_stream_read_by_another_name_or_from_a_field_is_the_same_stream() {
    for (before, first, second) in [
        ("other = items", "items", "other"),
        ("other = items
    third = other", "other", "third"),
        ("held = Held(items)", "held.items", "held.items"),
        ("held = Held(items)
    again = held
    taken = held.items", "again.items", "taken"),
    ] {
        let body = format!("    items = numbers()
    {before}
    parallel:
        a = drain({first})
        b = drain({second})
    return a + b
");
        assert_eq!(told(&body), [("a".to_string(), "b".to_string())], "{body}");
    }
    // A name given a stream of its own since, or a field of another record.
    for (before, first, second) in [
        ("other = items
    items = numbers()", "items", "other"),
        ("other = items
    other = numbers()", "items", "other"),
        ("held = Held(items)
    taken = held.items
    held.items = numbers()", "held.items", "taken"),
        ("held = Held(items)
    more = Held(numbers())", "held.items", "more.items"),
    ] {
        let body = format!("    items = numbers()
    {before}
    parallel:
        a = drain({first})
        b = drain({second})
    return a + b
");
        assert_eq!(told(&body), [], "{body}");
    }
}

#[test]
fn a_stream_of_its_own_for_each_arm_or_a_list_for_both_says_nothing() {
    for body in [
        "    first = numbers()\n    second = numbers()\n    parallel:\n        a = drain(first)\n        b = drain(second)\n    return a + b\n",
        "    parallel:\n        a = drain(numbers())\n        b = drain(numbers())\n    return a + b\n",
        "    n = 2\n    parallel:\n        a = add(n, 1)\n        b = add(n, 2)\n    return a + b\n",
        "    items = numbers()\n    parallel:\n        a = drain(items)\n        b = add(1, 2)\n    return a + b\n",
    ] {
        assert_eq!(told(body), [], "{body}");
    }
}

/// What the warning says to do compiles, and is not warned about.
#[test]
fn the_stream_read_into_a_list_first_says_nothing() {
    let src = format!(
        "{STREAMS}agent size(items: List<Int>) -> Int:\n    return items.length()\n\nagent main() -> Int:\n    all: List<Int> = []\n    for item in numbers():\n        all.append(item)\n    parallel:\n        a = size(all)\n        b = size(all)\n    return a + b\n"
    );
    let checked = check(&src);
    assert!(checked.errors.is_empty() && checked.warnings.iter().all(|w| !matches!(w.kind, TypeWarningKind::StreamReadByTwoArms { .. })), "{:?} {:?}", checked.errors, checked.warnings);
}
