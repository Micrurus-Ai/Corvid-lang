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
        assert!(refused.contains("`Ticket.subject`: Write text of 1 to 80 characters that is not blank (this value is "), "{blank:?}: {refused}");
    }
    // The length still holds.
    let long = ran(&made(&"x".repeat(81))).await.expect_err("too long");
    assert!(long.contains("which `len_between(1, 80) and not_blank` refuses)"), "{long}");
}

#[tokio::test]
async fn it_stands_alone_in_either_order_and_on_a_parameter() {
    let alone = "type Note:\n    text: String where not_blank\n\nagent made(text: String) -> String:\n    return Note(text).text\n\nagent main() -> String:\n    return made(\" \")\n";
    let refused = ran(alone).await.expect_err("blank");
    assert!(refused.contains("`Note.text`: Write text that is not blank (this value is "), "{refused}");
    // Written the other way round, it is the same rule.
    let other_way = "type Ticket:\n    subject: String where not_blank and len_between(1, 80)\n\nagent made(subject: String) -> String:\n    return Ticket(subject).subject\n\nagent main() -> String:\n    return made(\"  \")\n";
    assert!(ran(other_way).await.expect_err("blank").contains("which `len_between(1, 80) and not_blank` refuses)"));
    // A parameter is held when the call starts: text that arrives blank
    // at run time is refused there.
    let parameter = "agent titled(title: String where not_blank) -> String:\n    return title\n\nagent passed(text: String) -> String:\n    return titled(text)\n\nagent main() -> String:\n    return passed(\"   \")\n";
    let on_a_parameter = ran(parameter).await.expect_err("blank");
    assert!(on_a_parameter.contains("not_blank"), "{on_a_parameter}");
    // Blank text written in the call itself is refused before anything runs.
    let written = errors("agent titled(title: String where not_blank) -> String:\n    return title\n\nagent main() -> String:\n    return titled(\"   \")\n");
    assert!(written.iter().any(|m| m.contains("`title`: Write text that is not blank (this value is \"   \", which `not_blank` refuses, in this call to `titled`)")), "{written:?}");
}

/// A form's one-line field holds the rule in the browser with a
/// `pattern`, which says the rule's length too. HTML does not define that
/// attribute on a `textarea`, so a box of several lines keeps `required`
/// and its least length and carries the same pattern for the page script
/// to check (`data-corvid-pattern`); the server's check decides.
#[tokio::test]
async fn a_form_holds_it_with_a_pattern_on_one_line_and_for_the_script_on_a_box_of_several() {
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
    assert!(title.starts_with("<input required minlength=\"1\" pattern=\"(?=[\\s\\S]{1,80}$)[\\s\\S]*\\S[\\s\\S]*\" "), "{title}");
    assert!(body.starts_with("<textarea "), "{body}");
    assert!(
        body.contains(" required minlength=\"1\" data-corvid-pattern=\"(?=[\\s\\S]{1,2000}$)[\\s\\S]*\\S[\\s\\S]*\" data-corvid-refused=\"Write text of 1 to 2000 characters that is not blank.\" name=\"body\""),
        "{body}"
    );
    assert!(!body.contains(" pattern="), "a box of several lines has no `pattern` of HTML's: {body}");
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
        assert!(refused.iter().any(|m| m.contains("a length with `not_blank`, and a range with `at_most_places`, are the pairs of rules that can be joined today")), "{joined}: {refused:?}");
    }
    // The author's own words may follow it, as they follow every rule
    // (`a_built_in_rule_says_the_authors_words.rs`).
    let with_else = errors("type Note:\n    text: String where not_blank else \"Write something\"\n\nagent main() -> Int:\n    return 1\n");
    assert!(with_else.is_empty(), "{with_else:?}");
}

#[path = "support/printed_text.rs"]
mod printed_text;

#[test]
fn remove_only_the_line_ending_added_by_the_program() {
    use printed_text::decode;
    assert_eq!(decode("  x  \r\n", true), "  x  ");
    assert_eq!(decode("  x  \n", false), "  x  ");
    assert_eq!(decode("x\n\n", false), "x\n");
    assert_eq!(decode("x\r\n\r\n", true), "x\n");
    assert_eq!(decode("x\r\r\n", true), "x\r");
    assert_eq!(decode("x\r\n", false), "x\r");
    assert_eq!(decode("x\r\r\ny\r\n", true), "x\r\ny");
}

/// What `main` of `source` gives on the interpreter and as a built
/// binary: its text, or the sentence it stopped with. A built binary that
/// runs to its end frees everything it made.
async fn both_ways(source: &str) -> (Result<String, String>, Result<String, String>) {
    let interpreted = ran(source).await;
    let ir = compile_to_ir(source).expect("compiles");
    corvid_driver::native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, source).expect("write");
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let native = if output.status.success() {
        let count = |name: &str| -> i64 {
            stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
        };
        assert_eq!(count("ALLOCS"), count("RELEASES"), "{stderr}");
        Ok(printed_text::answer(&output.stdout).to_string())
    } else {
        let line = stderr.lines().find_map(|line| line.strip_prefix("corvid: runtime error: ")).unwrap_or_else(|| panic!("no runtime error in {stderr}"));
        Err(line.to_string())
    };
    (interpreted, native)
}

/// The two tiers refuse the same text with the same sentence, and keep the
/// same text. White space is the one rule both ask, so a no-break space is
/// blank on each.
#[tokio::test]
async fn a_built_program_refuses_blank_text_as_the_interpreter_does() {
    let made = |subject: &str| format!("{TICKET}agent made(subject: String) -> String:\n    return Ticket(subject).subject\n\nagent main() -> String:\n    return made(\"{subject}\")\n");
    for kept in ["Printer on fire", "  x  ", "\u{00e9}"] {
        let (interpreted, native) = both_ways(&made(kept)).await;
        assert_eq!(interpreted, Ok(kept.to_string()));
        assert_eq!(native, interpreted, "{kept:?}");
    }
    for (blank, shown) in [("   ", "\"   \""), ("\\t", "\"\\t\""), ("\u{00a0}\u{2003}", "\"\u{00a0}\u{2003}\"")] {
        let (interpreted, native) = both_ways(&made(blank)).await;
        let sentence = format!("`Ticket.subject`: Write text of 1 to 80 characters that is not blank (this value is {shown}, which `len_between(1, 80) and not_blank` refuses)");
        assert!(interpreted.as_ref().expect_err("blank").contains(&sentence), "{blank:?}: {interpreted:?}");
        assert_eq!(native, Err(sentence), "{blank:?}");
    }
    // The length still holds on both.
    let (interpreted, native) = both_ways(&made(&"x".repeat(81))).await;
    let long = native.expect_err("too long");
    assert!(long.starts_with("`Ticket.subject`: Write text of 1 to 80 characters that is not blank (this value is ") && long.ends_with(", which `len_between(1, 80) and not_blank` refuses)"), "{long}");
    assert!(interpreted.expect_err("too long").contains(&long));

    // Alone, a rule with no length asks for a character at least.
    let alone = |text: &str| format!("type Note:\n    text: String where not_blank\n\nagent made(text: String) -> String:\n    return Note(text).text\n\nagent main() -> String:\n    return made(\"{text}\")\n");
    for text in ["", " "] {
        let (interpreted, native) = both_ways(&alone(text)).await;
        let sentence = native.expect_err("blank");
        assert_eq!(sentence, format!("`Note.text`: Write text that is not blank (this value is \"{text}\", which `not_blank` refuses)"));
        assert!(interpreted.expect_err("blank").contains(&sentence));
    }

    // A parameter is held when the call starts, on both.
    let parameter = "agent titled(title: String where not_blank) -> String:\n    return title\n\nagent passed(text: String) -> String:\n    return titled(text)\n\nagent main() -> String:\n    return passed(\"   \")\n";
    let (interpreted, native) = both_ways(parameter).await;
    let sentence = native.expect_err("blank");
    assert_eq!(sentence, "`title`: Write text that is not blank (this value is \"   \", which `not_blank` refuses, in this call to `titled`)");
    assert!(interpreted.expect_err("blank").contains(&sentence));
}
