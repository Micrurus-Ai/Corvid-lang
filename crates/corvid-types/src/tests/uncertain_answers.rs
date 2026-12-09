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

/// `Uncertain<T>` is written in a `fn`'s or an `agent`'s signature and on
/// a local, to keep a confidence across a call and read it there. A plain
/// value fits such a parameter (CV-3b).
#[test]
fn uncertain_is_written_in_a_signature_and_on_a_local() {
    let ty = local_types(
        "\
fn how_sure(label: Uncertain<String>) -> Float:
    return label.confidence()

agent pick(ticket: String) -> Uncertain<String>:
    return classify(ticket)

agent main(ticket: String) -> Float:
    kept: Uncertain<String> = pick(ticket)
    fixed = how_sure(\"certain\")
    return how_sure(kept)
",
    );
    assert_eq!(ty("kept"), "Uncertain<String>");
    assert_eq!(ty("fixed"), "Float");
}

fn refusals(body: &str) -> Vec<String> {
    let src = format!("{DECLS}{body}");
    let (_, _, checked) = checked_with_file(&src);
    checked
        .errors
        .iter()
        .filter(|e| matches!(e.kind, crate::errors::TypeErrorKind::UncertainNotWritableHere { .. }))
        .map(|e| e.kind.message())
        .collect()
}

/// Where a value crosses JSON, `Uncertain<T>` waits for the form that
/// carries the confidence, and is refused by name until then.
#[test]
fn uncertain_is_refused_by_name_where_it_has_no_form_yet() {
    // A record field and a route's response have their JSON form (CV-6a).
    let field = refusals("type Scored:
    label: Uncertain<String>
");
    assert!(field.is_empty(), "{field:?}");
    let tool = refusals("tool page(priority: Uncertain<String>) -> String\n");
    assert_eq!(tool, ["`Uncertain<T>` cannot be written in a tool's signature yet"]);
    let prompt = refusals("prompt rate(text: String) -> Uncertain<Int>:\n    \"\"\"Rate {text}\"\"\"\n");
    assert_eq!(prompt.len(), 1, "{prompt:?}");
    assert!(prompt[0].contains("its answer is already uncertain"), "{prompt:?}");
    let nested = refusals("fn f(x: List<Uncertain<String>>) -> Int:\n    return 1\n");
    assert!(nested.is_empty(), "inside a list in a fn signature is allowed: {nested:?}");
}

/// A value has one confidence, and a grounded value carries its own.
#[test]
fn uncertain_is_not_nested_with_the_other_wrappers() {
    for (written, says) in [
        ("Uncertain<Grounded<String>>", "around `Grounded<T>`"),
        ("Grounded<Uncertain<String>>", "inside `Grounded<...>`"),
        ("Uncertain<Uncertain<String>>", "around `Uncertain<T>`"),
    ] {
        let found = refusals(&format!("fn f(x: {written}) -> Int:\n    return 1\n"));
        assert!(found.iter().any(|m| m.contains(says)), "{written}: {found:?}");
    }
}

const GATED: &str = "\
effect paging:
    trust: autonomous_if_confident(0.8)

tool page_on_call(priority: String) -> String uses paging

fn shout(text: String) -> String:
    return text.to_upper()

";

fn lost_before_gate(body: &str) -> Vec<String> {
    let src = format!("{DECLS}{GATED}{body}");
    let (_, _, checked) = checked_with_file(&src);
    let (lost, other): (Vec<_>, Vec<_>) = checked
        .errors
        .iter()
        .partition(|e| matches!(e.kind, crate::errors::TypeErrorKind::ConfidenceLostBeforeGate { .. }));
    assert!(other.is_empty(), "unexpected errors: {other:?}");
    lost.iter().map(|e| src[e.span.start..e.span.end].to_string()).collect()
}

/// In a program that gates a call on confidence, a model's answer read as
/// a plain value is refused, where it is read: the gate would not see how
/// sure the model was (CV-5).
#[test]
fn a_confidence_lost_before_a_gate_is_a_compile_error() {
    let lost = lost_before_gate(
        "\
agent triage(ticket: String) -> String:
    priority = classify(ticket)
    loud = shout(priority)
    return page_on_call(loud)
",
    );
    assert_eq!(lost, ["priority"], "the argument to the plain parameter");

    let returned = lost_before_gate(
        "\
agent label_of(ticket: String) -> String:
    return classify(ticket)

agent triage(ticket: String) -> String:
    return page_on_call(label_of(ticket))
",
    );
    assert_eq!(returned, ["classify(ticket)"], "a helper that returns the answer as plain launders it");
}

/// What is not a loss: the gate's own argument, a condition, a slot that
/// keeps the confidence, and a drop written on purpose.
#[test]
fn a_confidence_kept_read_or_dropped_on_purpose_is_accepted() {
    let none = lost_before_gate(
        "\
fn how_sure(label: Uncertain<String>) -> Float:
    return label.confidence()

agent label_of(ticket: String) -> Uncertain<String>:
    return classify(ticket)

agent triage(ticket: String) -> String:
    priority = label_of(ticket)
    if priority == \"none\" or how_sure(priority) < 0.2:
        return \"skipped\"
    loud = shout(priority.ignoring_confidence())
    return page_on_call(priority.to_upper())
",
    );
    assert_eq!(none, Vec::<String>::new());
}

/// A program with no confidence gate drops a confidence silently, as
/// before.
#[test]
fn without_a_gate_a_confidence_is_dropped_silently() {
    let src = format!(
        "{DECLS}\
fn shout(text: String) -> String:
    return text.to_upper()

agent main(ticket: String) -> String:
    return shout(classify(ticket))
"
    );
    let (_, _, checked) = checked_with_file(&src);
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
    let dropped: Vec<&str> = checked.confidence_dropped_sites.iter().map(|span| &src[span.start..span.end]).collect();
    assert_eq!(dropped, ["classify(ticket)"], "the run-time value is the plain one at this site");
}
