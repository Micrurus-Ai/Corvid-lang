//! A prompt whose return type comes from another file is asked for, and
//! answered, as the same type declared in its own file is (market
//! readiness, item 665).
//!
//! The schema a prompt's reply is requested with described every imported
//! type as "some object". A live model was shown no options for an
//! imported choice, and the line a missing recorded answer says to paste
//! held `{}`, which the reader then refused. Each shape here is held to
//! two things: its schema is the one the same declarations give in one
//! file, and the line printed for a question nobody recorded, pasted
//! unchanged, answers it.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::llm::recorded::RecordedAnswers;
use std::path::Path;
use std::sync::Arc;

/// The file the types come from.
const KINDS: &str = "public choice Genre:\n    Fiction\n    Poetry\n\n\
                     public type Step:\n    | Wait\n    | Move(by: Int)\n\n\
                     public type Shelf:\n    genre: Genre\n    label: String\n";

/// The same declarations, written in the file that uses them.
const KINDS_HERE: &str = "choice Genre:\n    Fiction\n    Poetry\n\n\
                          type Step:\n    | Wait\n    | Move(by: Int)\n\n\
                          type Shelf:\n    genre: Genre\n    label: String\n";

const BOOK: &str = "type Book:\n    title: String\n    genre: Genre\n    later: Option<Genre>\n    every: List<Genre>\n    next: Step\n";

/// One way a file can name an imported type as a prompt's return type.
struct Shape {
    name: &'static str,
    import: &'static str,
    /// Declarations of the importing file's own.
    own: &'static str,
    returns: &'static str,
    /// The return type as the one-file program writes it.
    returns_here: &'static str,
    /// The placeholder answer the line to paste holds.
    placeholder: &'static str,
    /// What the notice says about the placeholder.
    says: &'static str,
}

const SHAPES: &[Shape] = &[
    Shape { name: "a choice brought in by name", import: "import \"./kinds\" use Genre", own: "", returns: "Genre", returns_here: "Genre", placeholder: "\"Fiction\"", says: "a placeholder, the first of Fiction, Poetry:" },
    Shape { name: "a choice brought in under another name", import: "import \"./kinds\" use Genre as Kind", own: "", returns: "Kind", returns_here: "Genre", placeholder: "\"Fiction\"", says: "a placeholder, the first of Fiction, Poetry:" },
    Shape { name: "a choice named through the module", import: "import \"./kinds\" as kinds", own: "", returns: "kinds.Genre", returns_here: "Genre", placeholder: "\"Fiction\"", says: "a placeholder, the first of Fiction, Poetry:" },
    Shape { name: "an optional choice", import: "import \"./kinds\" use Genre", own: "", returns: "Option<Genre>", returns_here: "Option<Genre>", placeholder: "\"Fiction\"", says: "a placeholder, the first of Fiction, Poetry (or `null` for none):" },
    Shape { name: "a list of a choice", import: "import \"./kinds\" use Genre", own: "", returns: "List<Genre>", returns_here: "List<Genre>", placeholder: "[]", says: "a placeholder (empty text, zero, or the first of each choice):" },
    Shape {
        name: "a choice whose options carry data",
        import: "import \"./kinds\" use Step",
        own: "",
        returns: "Step",
        returns_here: "Step",
        placeholder: r#"{"fields":[],"tag":"variant","type":"Step","variant":"Wait"}"#,
        says: "a placeholder, the first of Wait, Move:",
    },
    Shape {
        name: "a record of this file holding imported choices",
        import: "import \"./kinds\" use Genre, Step",
        own: BOOK,
        returns: "Book",
        returns_here: "Book",
        placeholder: r#"{"every":[],"genre":"Fiction","later":"Fiction","next":{"fields":[],"tag":"variant","type":"Step","variant":"Wait"},"title":""}"#,
        says: "a placeholder (empty text, zero, or the first of each choice):",
    },
    Shape {
        name: "an imported record",
        import: "import \"./kinds\" use Shelf",
        own: "",
        returns: "Shelf",
        returns_here: "Shelf",
        placeholder: r#"{"genre":"Fiction","label":""}"#,
        says: "a placeholder (empty text, zero, or the first of each choice):",
    },
    Shape {
        name: "an imported record named through the module",
        import: "import \"./kinds\" as kinds",
        own: "",
        returns: "List<kinds.Shelf>",
        returns_here: "List<Shelf>",
        placeholder: "[]",
        says: "a placeholder (empty text, zero, or the first of each choice):",
    },
];

fn program(head: &str, own: &str, returns: &str) -> String {
    format!(
        "{head}\n\n{own}\nprompt classify(title: String) -> {returns}:\n    \"Is this Fiction or Poetry: {{title}}\"\n\n\
         agent main() -> {returns}:\n    return classify(\"Odes\")\n"
    )
}

fn compiled(source: &str, path: &Path) -> corvid_ir::IrFile {
    std::fs::write(path, source).unwrap();
    compile_to_ir_with_config_at_path(source, path, None).unwrap_or_else(|d| panic!("{source}\n{d:#?}"))
}

fn reply_schema(ir: &corvid_ir::IrFile) -> serde_json::Value {
    let types: std::collections::HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let classify = ir.prompts.iter().find(|prompt| prompt.name == "classify").expect("the prompt");
    corvid_prompt_format::prompt_reply_schema(&classify.return_ty, &types).expect("a typed reply has a schema")
}

async fn run(ir: &corvid_ir::IrFile, answers: &Path) -> Result<String, String> {
    let runtime = corvid_runtime::Runtime::builder().llm(Arc::new(RecordedAnswers::new(answers))).default_model("recorded").build();
    run_ir_with_runtime(ir, None, vec![], &runtime).await.map(|value| value.to_string()).map_err(|error| error.user_facing_detail())
}

#[tokio::test]
async fn every_imported_shape_is_asked_for_as_declared_and_its_line_to_paste_answers_it() {
    for shape in SHAPES {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("kinds.cor"), KINDS).unwrap();
        let imported = compiled(&program(shape.import, shape.own, shape.returns), &dir.path().join("main.cor"));
        let one_file = compiled(&program(KINDS_HERE, shape.own, shape.returns_here), &dir.path().join("one_file.cor"));

        // What a model is asked for: the type, not "some object".
        let schema = reply_schema(&imported);
        assert_eq!(schema, reply_schema(&one_file), "{}: the schema is the declared type's", shape.name);

        // Nothing recorded: the notice holds a line to paste.
        let answers = dir.path().join("answers");
        let refused = run(&imported, &answers).await.expect_err("nothing is recorded yet");
        assert!(refused.contains(shape.says), "{}: {refused}", shape.name);
        let line = refused.lines().map(str::trim).find(|line| line.starts_with("{\"asked\"")).unwrap_or_else(|| panic!("{}: a line to paste in:\n{refused}", shape.name));
        let entry: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{}: {e}: {line}", shape.name));
        let placeholder: serde_json::Value = serde_json::from_str(shape.placeholder).unwrap();
        assert_eq!(entry["answer"], placeholder, "{}: {line}", shape.name);

        // Pasted unchanged, it answers the question, with the value the
        // one-file program reads from the same line.
        std::fs::create_dir_all(&answers).unwrap();
        std::fs::write(answers.join("classify.jsonl"), format!("{line}\n")).unwrap();
        let answered = run(&imported, &answers).await.unwrap_or_else(|error| panic!("{}: the pasted line is refused: {error}", shape.name));
        let here = run(&one_file, &answers).await.unwrap_or_else(|error| panic!("{}: one file: {error}", shape.name));
        assert_eq!(answered, here, "{}", shape.name);
    }
}

/// A reply an imported type refuses is refused in the words the same type
/// declared in the file gets, naming its options.
#[tokio::test]
async fn a_reply_an_imported_choice_refuses_names_its_options() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kinds.cor"), KINDS).unwrap();
    let imported = compiled(&program("import \"./kinds\" use Genre", "", "Genre"), &dir.path().join("main.cor"));
    let one_file = compiled(&program(KINDS_HERE, "", "Genre"), &dir.path().join("one_file.cor"));
    let answers = dir.path().join("answers");
    std::fs::create_dir_all(&answers).unwrap();
    std::fs::write(answers.join("classify.jsonl"), "{\"asked\":\"Is this Fiction or Poetry: \\\"Odes\\\"\",\"answer\":\"Drama\"}\n").unwrap();
    let refused = run(&imported, &answers).await.expect_err("Drama is not a genre");
    assert!(refused.contains("Fiction, Poetry"), "{refused}");
    assert_eq!(refused, run(&one_file, &answers).await.expect_err("Drama is not a genre"));
}

/// The reproduction's program, with `main` returning text so that a built
/// program can return it.
const MATCHED: &str = "import \"./kinds\" use Genre\n\n\
                       prompt classify(title: String) -> Genre:\n    \"Is this Fiction or Poetry: {title}\"\n\n\
                       agent main() -> String:\n    return match classify(\"Odes\"):\n        Fiction -> \"fiction\"\n        Poetry -> \"poetry\"\n";

/// A trace an earlier release wrote recorded an imported return type as
/// an object of any shape. It replays against the same program now that
/// the call records the type as declared.
#[tokio::test]
async fn a_trace_an_earlier_release_recorded_for_an_imported_type_still_replays() {
    use corvid_trace_schema::{read_events_from_path, write_events_to_path, TraceEvent};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kinds.cor"), KINDS).unwrap();
    let ir = compiled(MATCHED, &dir.path().join("main.cor"));
    let model = corvid_runtime::MockAdapter::new("mock-1").reply("classify", serde_json::json!("Poetry"));
    let runtime = corvid_runtime::Runtime::builder().llm(Arc::new(model)).default_model("mock-1").trace_to(&dir.path().join("traces")).build();
    let recorded = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the recording runs").to_string();
    assert_eq!(recorded, "\"poetry\"");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let mut events = read_events_from_path(&trace).unwrap();
    let mut calls = 0;
    for event in &mut events {
        if let TraceEvent::LlmCall { output_schema, .. } = event {
            let schema = output_schema.as_ref().expect("the call records its reply type");
            assert_eq!(corvid_public_json::schema::sum_type_name(schema), Some("Genre"), "{schema}");
            *output_schema = Some(serde_json::json!({ "type": "object" }));
            calls += 1;
        }
    }
    assert_eq!(calls, 1);
    let earlier = dir.path().join("earlier.jsonl");
    write_events_to_path(&earlier, &events).unwrap();

    let nobody = corvid_runtime::MockAdapter::new("mock-1");
    let replay = corvid_runtime::Runtime::builder().llm(Arc::new(nobody)).default_model("mock-1").replay_from(&earlier).build();
    let replayed = run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("the earlier trace replays").to_string();
    assert_eq!(replayed, recorded);
}

/// The same program as a built program: the reply is read into the
/// imported choice, as on the interpreter.
#[test]
fn a_prompt_returning_an_imported_choice_answers_alike_as_a_built_program() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kinds.cor"), KINDS).unwrap();
    let source = dir.path().join("main.cor");
    let ir = compiled(MATCHED, &source);
    assert_eq!(corvid_driver::native_ability(&ir), Ok(()), "the program runs natively");
    corvid_test_paths::linked_test_tools_staticlib();
    let built = corvid_driver::build_native_to_disk_with(&source, &[], &corvid_driver::NativeBuildOptions::for_tests()).unwrap();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let run = |reply: &str| {
        std::process::Command::new(built.output_path.as_ref().unwrap())
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", format!("{{\"classify\":[{reply}]}}"))
            .output()
            .unwrap()
    };
    let out = run("\"Poetry\"");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "poetry");
    // A reply the choice refuses names its options, as on the interpreter.
    let refused = run("\"Drama\"");
    assert!(!refused.status.success(), "{refused:?}");
    assert!(String::from_utf8_lossy(&refused.stderr).contains("Fiction, Poetry"), "{refused:?}");
}
