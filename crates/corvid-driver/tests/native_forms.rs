//! Forms in a built program (docs/proposals/forms-in-native-code.md):
//! `form_for`, `button_for`, `address_for` and the fields a page script
//! reads draw the same text on the interpreter and as a built binary,
//! because both call the one drawing in `corvid_runtime::browser_forms`.
//! A refusal stops both with the same sentence.

#[path = "support/printed_text.rs"]
mod printed_text;

use std::process::Command;

use corvid_driver::{build_or_get_cached_native, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;
use corvid_vm::Value;

const BOARD: &str = r#"
type Column:
    | Todo
    | Done

type Card:
    title: String where len_between(1, 80) and not_blank
    note: String where len_between(0, 500)
    points: Int where between(0, 10)
    weight: Float
    column: Column
    urgent: Bool

type Search:
    term: String
    column: Column

type Volume:
    level: Int where between(0, 11)
    muted: Bool
    label: String where len_between(1, 20)
    column: Column

action add_card(card: Card) -> Card requires anyone:
    return card

action archive(card: Int) -> Int requires anyone:
    return card

traces: none

server board:
    route GET "/shelves/{shelf}/notes/{id}" query Search -> html:
        return query.term

    route POST "/save" form Card -> html:
        return body.title
"#;

/// Run `agent main` on the interpreter and as a built binary: the
/// interpreter's answer or refusal, and the binary's standard output, or
/// its standard error when it fails. A run that succeeds must release
/// every allocation it made.
async fn both_tiers(main: &str) -> (Result<String, String>, Result<String, String>) {
    both_tiers_with(&format!("{BOARD}\n{main}"), &[]).await
}

/// [`both_tiers`] for a whole program, `src/main.cor`, beside the other
/// files it imports, each `(name, source)` in `src/`.
async fn both_tiers_with(program: &str, others: &[(&str, &str)]) -> (Result<String, String>, Result<String, String>) {
    let program = program.to_string();
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    for (name, text) in others {
        std::fs::write(src.join(name), text).unwrap();
    }
    let source = src.join("main.cor");
    std::fs::write(&source, &program).unwrap();
    let ir = compile_to_ir_with_config_at_path(&program, &source, None).unwrap_or_else(|e| panic!("program compiles: {e:#?}"));
    corvid_driver::native_ability(&ir).unwrap_or_else(|reason| panic!("native code runs every form: {reason}"));

    let runtime = Runtime::builder().build();
    let interpreted = match run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await {
        Ok(Value::String(text)) => Ok(text.to_string()),
        Ok(other) => panic!("main answers a String, not {}", other.type_name()),
        Err(error) => Err(error.to_string()),
    };

    corvid_test_paths::linked_test_tools_staticlib();
    let binary = build_or_get_cached_native(&source, &program, &ir, None).expect("native build").path;
    let output = Command::new(&binary).env("CORVID_DEBUG_ALLOC", "1").output().unwrap();
    let native = if output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let count = |key: &str| stderr.lines().find_map(|line| line.strip_prefix(key)).and_then(|n| n.trim().parse::<i64>().ok());
        assert!(count("ALLOCS=").is_some() && count("ALLOCS=") == count("RELEASES="), "every allocation is released: {stderr}");
        Ok(printed_text::answer(&output.stdout))
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    };
    (interpreted, native)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_form_is_drawn_alike_on_both_tiers() {
    let (interpreted, native) = both_tiers(
        r#"
agent main() -> String:
    card = Card("Plan <it> & \"ship\"", "line one", 3, 2.0, Done, false)
    out = form_for(add_card, card, "Add")
    out = out + "\n" + form_for(add_card, "Add one")
    out = out + "\n" + form_for("POST /save", card, "Save")
    out = out + "\n" + form_for("POST /save", "Save one")
    out = out + "\n" + button_for(archive, 42, "Archive")
    out = out + "\n" + button_for(add_card, card, "Again")
    out = out + "\n" + address_for("GET /shelves/{shelf}/notes/{id}", "top shelf", "7/8", Search("a b&c", Todo))
    return out
"#,
    )
    .await;
    let interpreted = interpreted.expect("the interpreter draws every form");
    // The drawing itself is held by the driver's form tests; this holds
    // that a built program draws it too.
    assert!(interpreted.contains(r#"<form method="POST" action="/actions/add_card" data-corvid-action="add_card">"#), "{interpreted}");
    assert!(interpreted.contains(r#"value="Plan &lt;it&gt; &amp; &quot;ship&quot;""#), "{interpreted}");
    assert!(interpreted.contains(r#"name="weight" value="2.0""#), "{interpreted}");
    assert!(interpreted.contains("/shelves/top%20shelf/notes/7%2F8?term=a%20b%26c&column=Todo"), "{interpreted}");
    assert_eq!(native.as_deref(), Ok(interpreted.as_str()), "a built program draws what the interpreter draws");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_fields_a_page_script_reads_are_alike_on_both_tiers() {
    let (interpreted, native) = both_tiers(
        r#"
agent main() -> String:
    fields = __browser_fields(Volume(7, true, "Kitchen", Done))
    out = ""
    for key in fields.keys():
        out = out + key + " = " + fields[key].unwrap_or([]).join(" | ") + "\n"
    return out
"#,
    )
    .await;
    let interpreted = interpreted.expect("the interpreter lists the fields");
    assert!(interpreted.contains("level = integer | 7 | 0 | 11"), "{interpreted}");
    assert_eq!(native.as_deref(), Ok(interpreted.as_str()), "a built program lists what the interpreter lists");
}

/// A form opens holding the values of a record's optional fields: a value
/// in its control, and nothing in a field that holds nothing. The
/// interpreter handed the drawing its own tagged form of an `Option`,
/// which the drawing does not read, and refused the form; it hands public
/// JSON now, as a built program does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_form_opens_holding_optional_values_alike_on_both_tiers() {
    let (interpreted, native) = both_tiers_with(
        r#"
choice Shade:
    Light
    Dark

type Profile:
    name: String
    note: Option<String> where len_between(1, 80)
    age: Option<Int> where between(0, 150)
    shade: Option<Shade>

action save(profile: Profile) -> String requires anyone:
    return profile.name

traces: none

agent main() -> String:
    held = form_for(save, Profile("Ada", Some("call back"), Some(36), Some(Dark)), "Save")
    empty = form_for(save, Profile("Ada", None, None, None), "Save")
    return held + "\n" + empty
"#,
        &[],
    )
    .await;
    let interpreted = interpreted.expect("the interpreter draws a form holding optional values");
    let (held, empty) = interpreted.split_once('\n').expect("two forms");
    assert!(held.contains(r#"name="note" value="call back""#), "{held}");
    assert!(held.contains(r#"name="age" value="36""#), "{held}");
    assert!(held.contains("<option selected>Dark</option>"), "{held}");
    assert!(empty.contains(r#"name="note" value="""#) && empty.contains(r#"name="age" value="""#), "{empty}");
    assert!(empty.contains(r#"<option value="" selected></option>"#), "{empty}");
    assert_eq!(native.as_deref(), Ok(interpreted.as_str()), "a built program draws what the interpreter draws");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_empty_path_part_is_refused_alike_on_both_tiers() {
    let (interpreted, native) = both_tiers(
        r#"
agent main() -> String:
    return address_for("GET /shelves/{shelf}/notes/{id}", "top", "", Search("a", Todo))
"#,
    )
    .await;
    let sentence = "was given an empty `id`, which would be the address of another page";
    let interpreted = interpreted.expect_err("the interpreter refuses an empty part");
    assert!(interpreted.contains(sentence), "{interpreted}");
    let native = native.expect_err("a built program refuses an empty part");
    assert!(native.contains(sentence), "{native}");
}

/// A record, and a choice, declared in another file and imported.
const KINDS: &str = r#"public type Column:
    | Todo
    | Done

public type Card:
    title: String where len_between(1, 80)
    column: Column
"#;

/// A blank form, and a form with values, for a record imported from
/// another file, and for a record of this file with an imported choice:
/// each is drawn like any other, alike on the interpreter and as a built
/// binary (readiness 15b).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_form_for_an_imported_record_is_drawn_alike_on_both_tiers() {
    let (interpreted, native) = both_tiers_with(
        r#"import "./kinds" use Card, Column

type Task:
    name: String
    column: Column

action add_card(card: Card) -> String requires anyone:
    return card.title

action add_task(task: Task) -> String requires anyone:
    return task.name

traces: none

server board:
    route POST "/save" form Card -> html:
        return body.title

agent main() -> String:
    out = form_for(add_card, "Add")
    out = out + "\n" + form_for("POST /save", "Save")
    out = out + "\n" + form_for(add_task, "Add task")
    out = out + "\n" + form_for(add_task, Task("Plan", Done), "Edit task")
    return out
"#,
        &[("kinds.cor", KINDS)],
    )
    .await;
    let interpreted = interpreted.expect("the interpreter draws a form for an imported record");
    let forms: Vec<&str> = interpreted.lines().collect();
    assert_eq!(forms.len(), 4, "{interpreted}");
    // The imported record's own fields, its rule and its choice's variants.
    assert!(forms[0].contains(r#"<form method="POST" action="/actions/add_card" data-corvid-action="add_card">"#), "{}", forms[0]);
    assert!(forms[0].contains(r#"name="title""#) && forms[0].contains("required"), "{}", forms[0]);
    assert!(forms[0].contains(r#"name="column""#) && forms[0].contains(">Todo<") && forms[0].contains(">Done<"), "{}", forms[0]);
    assert!(forms[1].contains(r#"action="/save""#) && forms[1].contains(r#"name="column""#), "{}", forms[1]);
    // A record of this file whose field is an imported choice.
    assert!(forms[2].contains(">Todo<") && forms[2].contains(">Done<"), "{}", forms[2]);
    assert!(forms[3].contains(r#"value="Plan""#) && forms[3].contains("<option selected>Done</option>"), "{}", forms[3]);
    assert_eq!(native.as_deref(), Ok(interpreted.as_str()), "a built program draws what the interpreter draws");
}

/// A record named from another file is found by its id in the merged
/// program, which the drawing's lookup by id relies on
/// (`corvid_runtime::browser_forms`): two files that each declare one
/// record, so both are first in their own file, draw each its own fields.
#[test]
fn records_from_two_files_each_draw_their_own_fields() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("cards.cor"), "public type Card:\n    title: String\n    points: Int\n").unwrap();
    std::fs::write(dir.path().join("notes.cor"), "public type Note:\n    body: String\n    pinned: Bool\n").unwrap();
    let main = "import \"./cards\" use Card\nimport \"./notes\" use Note\n\ntype Local:\n    count: Int\n\nagent main(card: Card, note: Note, local: Local) -> String:\n    return card.title + note.body\n";
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|e| panic!("program compiles: {e:#?}"));
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let agent = ir.agents.iter().find(|agent| agent.name == "main").expect("main");
    let imported: Vec<_> = agent
        .params
        .iter()
        .filter_map(|param| match &param.ty {
            corvid_types::Type::ImportedStruct(record) => Some(record.def_id),
            _ => None,
        })
        .collect();
    assert!(imported.len() == 2 && imported[0] != imported[1], "both records are named from their files, by different ids: {imported:?}");
    let mut drawn = Vec::new();
    for param in &agent.params {
        let id = match &param.ty {
            corvid_types::Type::ImportedStruct(record) => record.def_id,
            corvid_types::Type::Struct(id) => *id,
            other => panic!("a record, not {other:?}"),
        };
        drawn.push(corvid_runtime::browser_forms::blank_form("POST /save", id, "Save", false, None, &types).expect("draws"));
    }
    let names = |html: &str| html.match_indices("name=\"").map(|(at, _)| html[at + 6..].split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&drawn[0]), ["corvid_csrf", "title", "points"], "{}", drawn[0]);
    assert_eq!(names(&drawn[1]), ["corvid_csrf", "body", "pinned"], "{}", drawn[1]);
    assert_eq!(names(&drawn[2]), ["corvid_csrf", "count"], "{}", drawn[2]);
}
