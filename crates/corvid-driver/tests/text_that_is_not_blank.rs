//! `where not_blank`: text with at least one character that is not white
//! space (`docs/proposals/text-that-is-not-blank.md`).
//!
//! `title: String where len_between(1, 80)` reads as "a real title" and
//! accepts three spaces, because a space is a character. The second AI
//! tester's first application stored a ticket whose name was blank (market
//! readiness item 131). `not_blank` refuses it, alone or joined to a
//! length, on a record's field, a table's column and a parameter.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

/// What running `main` of `source` gives: its text, or why it stopped.
async fn ran(source: &str) -> Result<String, String> {
    let ir = compile_to_ir(source).unwrap_or_else(|e| panic!("must compile: {e:#?}"));
    let runtime = Runtime::builder().build();
    match run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await {
        Ok(Value::String(text)) => Ok(text.to_string()),
        Ok(other) => panic!("expected text, got {other:?}"),
        Err(stopped) => Err(stopped.to_string()),
    }
}

const TICKET: &str = "type Ticket:\n    subject: String where len_between(1, 80) and not_blank\n\n";

#[tokio::test]
async fn text_of_only_spaces_is_refused_where_a_length_alone_let_it_through() {
    // The fault: a length counts a space as a character.
    let by_length = "type Ticket:\n    subject: String where len_between(1, 80)\n\nagent made(subject: String) -> String:\n    return Ticket(subject).subject\n\nagent main() -> String:\n    return made(\"   \")\n";
    assert_eq!(ran(by_length).await, Ok("   ".to_string()));

    let made = |subject: &str| format!("{TICKET}agent made(subject: String) -> String:\n    return Ticket(subject).subject\n\nagent main() -> String:\n    return made(\"{subject}\")\n");
    assert_eq!(ran(&made("Printer on fire")).await, Ok("Printer on fire".to_string()));
    // Spaces, a tab and a line end are all white space; one letter among them is enough.
    assert_eq!(ran(&made("  x  ")).await, Ok("  x  ".to_string()));
    for blank in ["   ", "\\t", " \\n "] {
        let refused = ran(&made(blank)).await.expect_err("blank text is refused");
        assert!(refused.contains("`Ticket.subject` must be len_between(1, 80) and not_blank"), "{blank:?}: {refused}");
    }
    // The length still holds.
    let long = ran(&made(&"x".repeat(81))).await.expect_err("too long");
    assert!(long.contains("must be len_between(1, 80) and not_blank"), "{long}");
}

#[tokio::test]
async fn it_stands_alone_in_either_order_and_on_a_parameter() {
    let alone = "type Note:\n    text: String where not_blank\n\nagent made(text: String) -> String:\n    return Note(text).text\n\nagent main() -> String:\n    return made(\" \")\n";
    let refused = ran(alone).await.expect_err("blank");
    assert!(refused.contains("`Note.text` must be not_blank"), "{refused}");
    // Written the other way round, it is the same rule.
    let other_way = "type Ticket:\n    subject: String where not_blank and len_between(1, 80)\n\nagent made(subject: String) -> String:\n    return Ticket(subject).subject\n\nagent main() -> String:\n    return made(\"  \")\n";
    assert!(ran(other_way).await.expect_err("blank").contains("must be len_between(1, 80) and not_blank"));
    // A parameter is held when the call starts: text that arrives blank
    // at run time is refused there.
    let parameter = "agent titled(title: String where not_blank) -> String:\n    return title\n\nagent passed(text: String) -> String:\n    return titled(text)\n\nagent main() -> String:\n    return passed(\"   \")\n";
    let on_a_parameter = ran(parameter).await.expect_err("blank");
    assert!(on_a_parameter.contains("not_blank"), "{on_a_parameter}");
    // Blank text written in the call itself is refused before anything runs.
    let written = errors("agent titled(title: String where not_blank) -> String:\n    return title\n\nagent main() -> String:\n    return titled(\"   \")\n");
    assert!(written.iter().any(|m| m.contains("`title` is \"   \", outside `not_blank`, in this call to `titled`")), "{written:?}");
}

/// A form's one-line field holds the rule in the browser with a
/// `pattern`. A box of several lines carried the same attribute, which
/// HTML does not define on a `textarea`; it keeps `required` and its least
/// length, and the server's check decides.
#[tokio::test]
async fn a_form_holds_it_with_a_pattern_on_one_line_and_not_on_a_box_of_several() {
    let source = [
        "type Note:",
        "    title: String where len_between(1, 80) and not_blank",
        "    body: String where len_between(1, 2000) and not_blank",
        "",
        "action save(note: Note) -> String requires anyone:",
        "    return note.title",
        "",
        "agent main() -> String:",
        "    return form_for(save, \"Save\")",
        "",
    ]
    .join("\n");
    let form = ran(&source).await.expect("the form is drawn");
    let control = |label: &str| -> String {
        let after = form.split(&format!("<label>{label}")).nth(1).unwrap_or_else(|| panic!("no {label}: {form}"));
        after.split("</label>").next().unwrap().to_string()
    };
    let (title, body) = (control("Title"), control("Body"));
    assert!(title.starts_with("<input required minlength=\"1\" pattern=\""), "{title}");
    assert!(body.starts_with("<textarea "), "{body}");
    assert!(body.contains(" required minlength=\"1\" name=\"body\""), "{body}");
    assert!(!body.contains("pattern"), "a box of several lines has no pattern: {body}");
}

#[test]
fn a_blank_constant_is_refused_before_anything_runs() {
    let written = errors(&format!("{TICKET}agent main() -> String:\n    return Ticket(\"   \").subject\n"));
    assert!(written.iter().any(|m| m.contains("subject")), "{written:?}");
}

#[test]
fn it_is_said_of_text_and_only_a_length_joins_it() {
    // Blank is said of text.
    let on_a_number = errors("type Order:\n    quantity: Int where not_blank\n\nagent main() -> Int:\n    return 1\n");
    assert!(on_a_number.iter().any(|m| m.contains("`not_blank` requires a String")), "{on_a_number:?}");
    let on_a_list = errors("type Order:\n    lines: List<String> where len_between(1, 9) and not_blank\n\nagent main() -> Int:\n    return 1\n");
    assert!(on_a_list.iter().any(|m| m.contains("requires a String")), "{on_a_list:?}");
    // Narrowed for now, by name: no other pair of rules is joined, and
    // none is read as its first rule alone.
    for joined in ["between(1, 9) and not_blank", "len_between(1, 80) and valid_sku", "not_blank and between(1, 9)"] {
        let refused = errors(&format!("type Order:\n    sku: String where {joined}\n\nagent main() -> Int:\n    return 1\n"));
        assert!(refused.iter().any(|m| m.contains("the one pair of rules that can be joined today")), "{joined}: {refused:?}");
    }
    // The built-in rule says what it refused in its own words.
    let with_else = errors("type Note:\n    text: String where not_blank else \"Write something\"\n\nagent main() -> Int:\n    return 1\n");
    assert!(with_else.iter().any(|m| m.contains("the built-in `not_blank` says what it refused in its own words")), "{with_else:?}");
}

/// Narrowed for now, by name: native code checks a length and not this.
#[test]
fn a_native_build_refuses_it_by_name_and_never_leaves_the_rule_out() {
    let field = compile_to_ir(&format!("{TICKET}agent main() -> String:\n    return Ticket(\"Printer\").subject\n")).expect("compiles");
    assert_eq!(
        corvid_driver::native_ability(&field).expect_err("not native yet").to_string(),
        "`Ticket.subject` must not be blank (`not_blank`), which native code does not check yet; it runs on the interpreter (`corvid run --target interp`)"
    );
    let parameter = compile_to_ir("agent titled(title: String where not_blank) -> String:\n    return title\n\nagent main() -> String:\n    return titled(\"x\")\n").expect("compiles");
    assert!(corvid_driver::native_ability(&parameter).expect_err("not native yet").to_string().starts_with("`titled(title)` must not be blank"));
}
