//! A built-in rule on an `Option` of its type holds the value when there
//! is one, and passes when there is none
//! (`docs/proposals/a-rule-on-an-optional-field.md`).
//!
//! `note: Option<String> where len_between(1, 10)` refuses `Some("")` and
//! `Some` of eleven characters, and keeps `None` and `Some("hello")`, on a
//! record built or updated, a field assigned, a call with a ruled optional
//! parameter, a table row written, and text read with `from_json`. A range
//! on an `Option<Int>` and on an `Option<Decimal>`, places included, hold
//! the same way, and the author's own words are said.
//!
//! Each case is written once and run on the interpreter and as a built
//! binary, the binary answering or stopping as the interpreter does.

#[path = "support/both_engines.rs"]
mod engines;
use engines::{both_engines, built, interpreted, stopped_with};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

const TYPES: &str = "
type Contact:
    name: String
    note: Option<String> where len_between(1, 10)
    age: Option<Int> where between(0, 150) else \"Write an age from 0 to 150\"
    tip: Option<Decimal> where between(0, 100) and at_most_places(2)
    tags: Option<List<String>> where len_between(1, 2)
";

/// Reads text as an optional value, so each value is computed and not a
/// constant the compiler would check itself: `-` is `None`.
const READERS: &str = "
fn maybe_text(text: String) -> Option<String>:
    if text == \"-\":
        return None
    return Some(text)

fn maybe_int(text: String) -> Option<Int>:
    if text == \"-\":
        return None
    return match text.parse_int():
        Ok(n) -> Some(n)
        Err(why) -> None

fn maybe_decimal(text: String) -> Option<Decimal>:
    if text == \"-\":
        return None
    return match text.parse_decimal():
        Ok(amount) -> Some(amount)
        Err(why) -> None

fn shown_text(value: Option<String>) -> String:
    return match value:
        Some(text) -> \"some \" + text
        None -> \"none\"

fn shown_int(value: Option<Int>) -> String:
    return match value:
        Some(n) -> \"some \" + n.to_string()
        None -> \"none\"

fn shown_decimal(value: Option<Decimal>) -> String:
    return match value:
        Some(amount) -> \"some \" + amount.to_string()
        None -> \"none\"
";

/// `body`, whose `answer` takes the value as text, as a whole program
/// whose `main` hands it `text`.
fn program(body: &str, text: &str) -> String {
    format!("{TYPES}{READERS}\n{body}\nagent main() -> String:\n    return answer(\"{text}\")\n")
}

/// A record built in code: `None` passes, a value that keeps the rule is
/// kept, and one that breaks it stops both engines with the interpreter's
/// sentence, showing the value the `Option` holds.
async fn a_record_built_in_code_holds_the_rule_on_each_optional_field() {
    let note = "agent answer(text: String) -> String:\n    return shown_text(Contact(\"ana\", maybe_text(text), None, None, None).note)\n";
    assert_eq!(both_engines(&program(note, "-")).await, Ok("none".into()));
    assert_eq!(both_engines(&program(note, "hello")).await, Ok("some hello".into()));
    for (outside, shown) in [("", "\"\""), ("eleven char", "\"eleven char\"")] {
        let stopped = both_engines(&program(note, outside)).await.unwrap_err();
        stopped_with(&stopped, &format!("`Contact.note`: Write text of 1 to 10 characters (this value is {shown}, which `len_between(1, 10)` refuses)"));
    }

    let age = "agent answer(text: String) -> String:\n    return shown_int(Contact(\"ana\", None, maybe_int(text), None, None).age)\n";
    assert_eq!(both_engines(&program(age, "-")).await, Ok("none".into()));
    assert_eq!(both_engines(&program(age, "0")).await, Ok("some 0".into()));
    assert_eq!(both_engines(&program(age, "150")).await, Ok("some 150".into()));
    let stopped = both_engines(&program(age, "151")).await.unwrap_err();
    // The author's own words, for an `Option` as for its type.
    stopped_with(&stopped, "`Contact.age`: Write an age from 0 to 150 (this value is 151, which `between(0, 150)` refuses)");

    let tip = "agent answer(text: String) -> String:\n    return shown_decimal(Contact(\"ana\", None, None, maybe_decimal(text), None).tip)\n";
    assert_eq!(both_engines(&program(tip, "-")).await, Ok("none".into()));
    assert_eq!(both_engines(&program(tip, "12.5")).await, Ok("some 12.5".into()));
    for outside in ["1.005", "100.01", "-1"] {
        let stopped = both_engines(&program(tip, outside)).await.unwrap_err();
        stopped_with(&stopped, &format!("`Contact.tip`: Write a number between 0 and 100 with at most 2 decimal places (this value is {outside}, which `between(0, 100) and at_most_places(2)` refuses)"));
    }

    let tags = "agent answer(text: String) -> String:\n    tags: Option<List<String>> = None\n    if text != \"-\":\n        tags = Some(text.split(\",\"))\n    contact = Contact(\"ana\", None, None, None, tags)\n    return match contact.tags:\n        Some(list) -> \"some \" + list.length().to_string()\n        None -> \"none\"\n";
    assert_eq!(both_engines(&program(tags, "-")).await, Ok("none".into()));
    assert_eq!(both_engines(&program(tags, "a,b")).await, Ok("some 2".into()));
    let stopped = both_engines(&program(tags, "a,b,c")).await.unwrap_err();
    stopped_with(&stopped, "`Contact.tags`: Send a list of 1 to 2 items (this value is a list of 3 items, which `len_between(1, 2)` refuses)");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_built_in_code_holds_the_rule_on_each_optional_field_on_both_engines() {
    a_record_built_in_code_holds_the_rule_on_each_optional_field().await;
}

/// A record update and a field assignment are checked as a new record is,
/// and setting the field back to `None` passes.
async fn an_update_and_an_assignment_hold_the_rule_too() {
    let assigned = "agent answer(text: String) -> String:\n    contact = Contact(\"ana\", Some(\"first\"), None, None, None)\n    contact.note = maybe_text(text)\n    return shown_text(contact.note)\n";
    assert_eq!(both_engines(&program(assigned, "-")).await, Ok("none".into()));
    assert_eq!(both_engines(&program(assigned, "second")).await, Ok("some second".into()));
    let stopped = both_engines(&program(assigned, "")).await.unwrap_err();
    stopped_with(&stopped, "`Contact.note`: Write text of 1 to 10 characters (this value is \"\", which `len_between(1, 10)` refuses)");

    let updated = "agent answer(text: String) -> String:\n    base = Contact(\"ana\", None, None, None, None)\n    changed = Contact { note: maybe_text(text), ..base }\n    return shown_text(changed.note)\n";
    assert_eq!(both_engines(&program(updated, "fine")).await, Ok("some fine".into()));
    let stopped = both_engines(&program(updated, "far too long")).await.unwrap_err();
    stopped_with(&stopped, "`Contact.note`: Write text of 1 to 10 characters (this value is \"far too long\", which `len_between(1, 10)` refuses)");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_and_an_assignment_hold_the_rule_too_on_both_engines() {
    an_update_and_an_assignment_hold_the_rule_too().await;
}

/// A call with a ruled optional parameter is checked when it starts, and
/// `None` passes.
async fn a_ruled_optional_parameter_is_checked_when_the_call_starts() {
    let body = "agent greet(nickname: Option<String> where len_between(2, 8) and not_blank) -> String:\n    return \"hello \" + shown_text(nickname)\n\n\
                agent answer(text: String) -> String:\n    return greet(maybe_text(text))\n";
    assert_eq!(both_engines(&program(body, "-")).await, Ok("hello none".into()));
    assert_eq!(both_engines(&program(body, "bo")).await, Ok("hello some bo".into()));
    for (outside, shown) in [("b", "\"b\""), ("   ", "\"   \""), ("much too long", "\"much too long\"")] {
        let stopped = both_engines(&program(body, outside)).await.unwrap_err();
        stopped_with(&stopped, &format!("`nickname`: Write text of 2 to 8 characters that is not blank (this value is {shown}, which `len_between(2, 8) and not_blank` refuses, in this call to `greet`)"));
    }
    let counted = "agent count(limit: Option<Int> where between(1, 50)) -> String:\n    return \"limit \" + shown_int(limit)\n\n\
                   agent answer(text: String) -> String:\n    return count(maybe_int(text))\n";
    assert_eq!(both_engines(&program(counted, "-")).await, Ok("limit none".into()));
    assert_eq!(both_engines(&program(counted, "50")).await, Ok("limit some 50".into()));
    let stopped = both_engines(&program(counted, "500")).await.unwrap_err();
    stopped_with(&stopped, "`limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `count`)");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_ruled_optional_parameter_is_checked_when_the_call_starts_on_both_engines() {
    a_ruled_optional_parameter_is_checked_when_the_call_starts().await;
}

/// Text read with `from_json` is held by the decoder both engines share:
/// the field left out and `null` are `None`, and a value is held to the
/// rule, refused in words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn from_json_holds_the_rule_when_the_field_has_a_value_on_both_engines() {
    let source = |json: &str| {
        let json = json.replace('"', "\\\"");
        format!(
            "type Profile:\n    name: String\n    note: Option<String> where len_between(1, 10)\n\n\
             agent read(text: String) -> String:\n    return match Profile.from_json(text):\n        Ok(profile) -> match profile.note:\n            Some(note) -> \"note \" + note\n            None -> \"no note\"\n        Err(problem) -> problem.path + \": expected \" + problem.expected + \", found \" + problem.found\n\n\
             agent main() -> String:\n    return read(\"{json}\")\n"
        )
    };
    assert_eq!(both_engines(&source(r#"{"name":"ana"}"#)).await, Ok("no note".into()));
    assert_eq!(both_engines(&source(r#"{"name":"ana","note":null}"#)).await, Ok("no note".into()));
    assert_eq!(both_engines(&source(r#"{"name":"ana","note":"hi"}"#)).await, Ok("note hi".into()));
    let refused = both_engines(&source(r#"{"name":"ana","note":""}"#)).await.expect("a refusal is an answer");
    assert_eq!(refused, "note: expected text of 1 to 10 characters, found \"\"");
}

fn address_book(settings: &str) -> String {
    format!(
        "database book:\n{settings}\n\ntable Entry:\n    key id: Int numbered\n    phone: Option<String> where len_between(3, 15)\n{READERS}\n\
         agent added(text: String) -> String:\n    entry = Entry.add(maybe_text(text))\n    return \"entry \" + entry.id.to_string() + \" \" + shown_text(entry.phone)\n\n\
         agent count() -> String:\n    n = 0\n    for entry in Entry.where(fn (e) -> e.id > 0):\n        n = n + 1\n    return n.to_string()\n"
    )
}

/// The table's steps, each its own `main`, in order: what each calls, and
/// what it answers or the sentence it stops with.
fn address_book_steps() -> Vec<(String, Result<String, String>)> {
    vec![
        ("added(\"-\")".to_string(), Ok("entry 1 none".to_string())),
        ("added(\"555-0100\")".to_string(), Ok("entry 2 some 555-0100".to_string())),
        ("added(\"55\")".to_string(), Err("`Entry.phone`: Write text of 3 to 15 characters (this value is \"55\", which `len_between(3, 15)` refuses)".to_string())),
        // Only the rows the rule admits were stored.
        ("count()".to_string(), Ok("2".to_string())),
    ]
}

/// A row written to a ruled optional column: `None` is stored, a value is
/// held to the rule, on each engine with its own database.
async fn a_ruled_optional_column_holds_its_rule() {
    for database in TestDatabase::every_engine().await {
        let source = address_book(&database.settings());
        database.create_tables(&source).await;
        for (call, expected) in address_book_steps() {
            let step = format!("{source}\nagent main() -> String:\n    return {call}\n");
            let answer = interpreted(&step).await;
            match &expected {
                Ok(text) => assert_eq!(answer.as_deref(), Ok(text.as_str()), "{call} on the interpreter, {}", database.label()),
                Err(sentence) => assert!(answer.as_ref().is_err_and(|stop| stop.contains(sentence.as_str())), "{call} on the interpreter, {}: {answer:?}", database.label()),
            }
        }
        database.finish().await;
    }
    for database in TestDatabase::every_engine().await {
        let source = address_book(&database.settings());
        database.create_tables(&source).await;
        for (call, expected) in address_book_steps() {
            let step = format!("{source}\nagent main() -> String:\n    return {call}\n");
            let answer = built(&step);
            match &expected {
                Ok(text) => assert_eq!(answer.as_deref(), Ok(text.as_str()), "{call} built, {}", database.label()),
                Err(sentence) => assert!(answer.as_ref().is_err_and(|stop| stop.contains(sentence.as_str())), "{call} built, {}: {answer:?}", database.label()),
            }
        }
        database.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_ruled_optional_column_holds_its_rule_on_both_engines() {
    a_ruled_optional_column_holds_its_rule().await;
}
