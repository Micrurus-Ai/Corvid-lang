//! Forms in a built program (docs/proposals/forms-in-native-code.md):
//! `form_for`, `button_for`, `address_for` and the fields a page script
//! reads draw the same text on the interpreter and as a built binary,
//! because both call the one drawing in `corvid_runtime::browser_forms`.
//! A refusal stops both with the same sentence.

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
    let program = format!("{BOARD}\n{main}");
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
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
        Ok(String::from_utf8(output.stdout).unwrap().strip_suffix('\n').expect("the answer is printed on its own line").to_string())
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
