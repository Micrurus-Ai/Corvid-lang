//! A prompt's answer is `Uncertain<T>` (confidence on values CV-2): the
//! type at the call, what an operation on it gives, and that a program
//! which never mentions confidence checks as it did before.

use super::checked_with_file;
use corvid_resolve::Binding;

const DECLS: &str = "\
type Verdict:
    label: String
    score: Int

prompt review(change: String) -> Verdict:
    \"\"\"Review {change}\"\"\"

prompt classify(ticket: String) -> String:
    \"\"\"Classify {ticket}\"\"\"

prompt find(term: String) -> Option<Verdict>:
    \"\"\"Find {term}\"\"\"

";

/// The source checked with no errors, and the type of each local by name.
#[track_caller]
fn local_types(body: &str) -> impl Fn(&str) -> String {
    let src = format!("{DECLS}{body}");
    let (_, resolved, checked) = checked_with_file(&src);
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
    move |name: &str| {
        resolved
            .bindings
            .iter()
            .find_map(|(span, binding)| match binding {
                Binding::Local(id) if &src[span.start..span.end] == name => checked.local_types.get(id),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no local named `{name}`"))
            .display_name()
    }
}

#[test]
fn a_prompts_answer_is_uncertain_and_operations_carry_it() {
    let ty = local_types(
        "\
agent main(change: String) -> Bool:
    verdict = review(change)
    label = verdict.label
    raised = verdict.score + 1
    high = verdict.score > 3
    loud = verdict.label.to_upper()
    words = verdict.label.split(\" \")
    first = words[0]
    for word in words:
        seen = word
    negated = not high
    if high and negated:
        return false
    return high
",
    );
    assert!(ty("verdict").starts_with("Uncertain<"), "{}", ty("verdict"));
    assert_eq!(ty("label"), "Uncertain<String>");
    assert_eq!(ty("raised"), "Uncertain<Int>");
    assert_eq!(ty("high"), "Uncertain<Bool>");
    assert_eq!(ty("loud"), "Uncertain<String>");
    assert_eq!(ty("words"), "Uncertain<List<String>>");
    assert_eq!(ty("first"), "Uncertain<String>");
    assert_eq!(ty("word"), "Uncertain<String>");
    assert_eq!(ty("negated"), "Uncertain<Bool>");
}

/// An uncertain argument or index makes a plain receiver's result
/// uncertain, as an operand does an operator's.
#[test]
fn an_uncertain_argument_or_index_marks_the_result() {
    let ty = local_types(
        "\
agent main(ticket: String, known: List<String>, by_label: Map<String, Int>) -> Bool:
    label = classify(ticket)
    listed = known.contains(label)
    count = by_label[label]
    joined = \"label: \" + label
    return listed
",
    );
    assert_eq!(ty("listed"), "Uncertain<Bool>");
    assert_eq!(ty("count"), "Uncertain<Option<Int>>");
    assert_eq!(ty("joined"), "Uncertain<String>");
}

#[test]
fn a_pattern_binds_uncertain_parts_and_arms_join_as_uncertain() {
    let ty = local_types(
        "\
agent main(term: String) -> String:
    kept = match find(term):
        Some(found) -> found.label
        None -> \"none\"
    plain_first = match find(term):
        None -> \"none\"
        Some(other) -> other.label
    return kept
",
    );
    assert!(ty("found").starts_with("Uncertain<"), "{}", ty("found"));
    assert_eq!(ty("kept"), "Uncertain<String>");
    assert_eq!(ty("plain_first"), "Uncertain<String>", "the order of the arms does not drop the confidence");
}

/// A program that never mentions confidence is written as before: the
/// answer goes wherever its value is wanted, a variable holding one takes
/// a plain value later, and a list may mix the two in either order.
#[test]
fn an_answer_goes_wherever_its_value_is_wanted() {
    let ty = local_types(
        "\
fn shout(text: String) -> String:
    return text.to_upper()

agent verdict_of(change: String) -> Verdict:
    return review(change)

agent main(ticket: String) -> String:
    label = classify(ticket)
    if label == \"\":
        label = \"unknown\"
    copy = Verdict(label, 1)
    mixed = [classify(ticket), \"fixed\"]
    plain_first = [\"fixed\", classify(ticket)]
    items = classify(ticket).split(\",\")
    items.append(\"more\")
    encoded = review(ticket).to_json()
    return shout(label)
",
    );
    assert!(!ty("copy").starts_with("Uncertain<"), "{}", ty("copy"));
    assert_eq!(ty("mixed"), "List<Uncertain<String>>");
    assert_eq!(ty("encoded"), "Uncertain<String>");
}

/// Each place an uncertain value is read as its value is recorded, so the
/// run-time value is unwrapped exactly there (CV-3) and the gate rule can
/// find a confidence lost (CV-5). A value that stays uncertain records
/// nothing.
#[test]
fn each_place_a_confidence_is_dropped_is_recorded() {
    let src = format!(
        "{DECLS}\
agent main(ticket: String) -> String:
    label = classify(ticket)
    return label
"
    );
    let (_, _, checked) = checked_with_file(&src);
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
    let dropped: Vec<&str> = checked.confidence_conversion_sites.iter().map(|span| &src[span.start..span.end]).collect();
    assert_eq!(dropped, ["label"], "only the returned value is converted");
}

/// A stream's items are held to `min_confidence` as they arrive, so a
/// streaming prompt's answer is the stream it declares.
#[test]
fn a_streaming_prompt_answers_its_stream() {
    let ty = local_types(
        "\
prompt narrate(topic: String) -> Stream<String>:
    \"\"\"Tell me about {topic}\"\"\"

agent main(topic: String) -> Stream<String>:
    parts = narrate(topic)
    return parts
",
    );
    assert_eq!(ty("parts"), "Stream<String>");
}

/// `value.confidence()` is a plain `Float`, read from a value that
/// carries one; a plain value has no such method (CV-3).
#[test]
fn confidence_is_read_only_from_a_value_that_carries_one() {
    let ty = local_types(
        "\
agent main(ticket: String) -> Float:
    label = classify(ticket)
    sure = label.confidence()
    shouted = label.to_upper().confidence()
    return sure
",
    );
    assert_eq!(ty("sure"), "Float");
    assert_eq!(ty("shouted"), "Float");

    let src = format!(
        "{DECLS}\
agent main(ticket: String) -> Float:
    return ticket.confidence()
"
    );
    let (_, _, checked) = checked_with_file(&src);
    assert!(
        matches!(
            checked.errors.as_slice(),
            [crate::errors::TypeError { kind: crate::errors::TypeErrorKind::UnknownMethod { method, .. }, .. }] if method == "confidence"
        ),
        "a plain value has no confidence: {:?}",
        checked.errors
    );
}
