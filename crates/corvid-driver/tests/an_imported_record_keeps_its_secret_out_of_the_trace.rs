//! A record declared in another file and holding a `Secret` is judged by
//! its declaration, however the importing file names it: `use Card`,
//! `use Card as Token`, the module's own name `club.Card`, or a record two
//! files away. Its text reaches the tool and never the recorded trace.
//! Before this was held, a record imported with `use` was treated as
//! holding a secret without looking, which kept a secret out but also hid
//! a refused request's plain value under `corvid serve` (readiness 667).

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::{ProgrammaticApprover, Runtime};
use std::path::Path;
use std::sync::{Arc, Mutex};

const NUMBER: &str = "whsec_live_51HdEzKpQ7rT";
const PIN: &str = "pin_4921_ZQ";

/// `club.cor` declares the card; its `holder` is declared one file
/// further, in `people.cor`, and holds a secret of its own.
const CLUB: &str = "import \"./people\" use Holder

public type Card:
    holder: Holder
    number: Secret
";

const PEOPLE: &str = "public type Holder:
    name: String
    pin: Secret
";

fn compile(main: &str) -> corvid_ir::IrFile {
    try_compile(main).unwrap_or_else(|errors| panic!("the program compiles: {errors:?}"))
}

fn try_compile(main: &str) -> Result<corvid_ir::IrFile, Vec<corvid_driver::Diagnostic>> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("repo root");
    let project = tempfile::tempdir().expect("tempdir");
    let src = project.path().join("src");
    std::fs::create_dir_all(src.join("std")).unwrap();
    for file in ["effects.cor", "secrets.cor"] {
        std::fs::copy(repo.join("std").join(file), src.join("std").join(file)).unwrap();
    }
    std::fs::write(src.join("club.cor"), CLUB).unwrap();
    std::fs::write(src.join("people.cor"), PEOPLE).unwrap();
    let main_path = src.join("main.cor");
    std::fs::write(&main_path, main).unwrap();
    compile_to_ir_with_config_at_path(main, &main_path, None)
}

/// Runs `main`, whose agent passes a card to `charge` and its holder to
/// `greet`, and returns what each tool received and the recorded trace.
async fn run(main: &str) -> (Vec<serde_json::Value>, String) {
    std::env::set_var("CARD_NUMBER", NUMBER);
    std::env::set_var("CARD_PIN", PIN);
    let ir = compile(main);
    let received = Arc::new(Mutex::new(Vec::new()));
    let (charged, greeted) = (received.clone(), received.clone());
    let trace_dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("charge", move |args| {
            let seen = charged.clone();
            async move {
                seen.lock().unwrap().push(args[0].clone());
                Ok(serde_json::json!("charged"))
            }
        })
        .tool("greet", move |args| {
            let seen = greeted.clone();
            async move {
                seen.lock().unwrap().push(args[0].clone());
                Ok(serde_json::json!("hello"))
            }
        })
        .trace_to(trace_dir.path())
        .build();
    run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("the run");
    let trace_path = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let trace = std::fs::read_to_string(&trace_path).expect("the trace file");
    let received = received.lock().unwrap().clone();
    (received, trace)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_imported_record_keeps_its_secret_out_of_the_trace_however_it_is_named() {
    // How the file names the two records, and how it builds them.
    let spellings = [
        (
            "use Card",
            "import \"./club\" use Card\nimport \"./people\" use Holder\n",
            "Card",
            "Holder",
        ),
        (
            "use Card as Token",
            "import \"./club\" use Card as Token\nimport \"./people\" use Holder as Person\n",
            "Token",
            "Person",
        ),
        ("club.Card", "import \"./club\" as club\nimport \"./people\" as people\n", "club.Card", "people.Holder"),
    ];
    for (spelling, imports, card, holder) in spellings {
        let main = format!(
            "import \"./std/secrets\" use secret\n{imports}\ntool charge(card: {card}) -> String\ntool greet(holder: {holder}) -> String\n\n\
agent main() -> Result<String, String>:\n    \
pin = secret(\"CARD_PIN\")?\n    \
number = secret(\"CARD_NUMBER\")?\n    \
card = {card}({holder}(\"Ada\", pin), number)\n    \
charge(card)\n    \
return Ok(greet(card.holder))\n"
        );
        let (received, trace) = run(&main).await;
        assert_eq!(received.len(), 2, "{spelling}: both tools ran: {received:?}");
        assert_eq!(received[0]["number"], NUMBER, "{spelling}: the tool receives the card's text");
        assert_eq!(received[0]["holder"]["pin"], PIN, "{spelling}: and the pin two files down");
        assert_eq!(received[1]["pin"], PIN, "{spelling}: the holder's own tool receives its pin");
        assert!(!trace.contains(NUMBER) && !trace.contains("whsec_"), "{spelling}: the trace never holds the card number:\n{trace}");
        assert!(!trace.contains(PIN), "{spelling}: nor the pin, declared two files away:\n{trace}");
        assert!(trace.contains("<redacted>"), "{spelling}: the trace records <redacted>:\n{trace}");
    }
}

/// So a refused request never has a secret's text to show back: an action
/// or a route whose input holds an imported record with a `Secret`, under
/// any of its names, does not compile.
#[test]
fn an_imported_record_with_a_secret_cannot_be_an_actions_or_a_routes_input() {
    for (imports, card) in [
        ("import \"./club\" use Card", "Card"),
        ("import \"./club\" use Card as Token", "Token"),
        ("import \"./club\" as club", "club.Card"),
    ] {
        let main = format!(
            "{imports}\n\naction pay(card: {card}) -> String requires anyone:\n    return \"paid\"\n\ntraces: none\n\nserver shop:\n    route POST \"/pay\" body {card} -> json String:\n        return \"paid\"\n"
        );
        let errors = try_compile(&main).err().unwrap_or_else(|| panic!("{card}: the program must not compile"));
        let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
        assert_eq!(codes, ["E0105", "E0105"], "{card}: the action and the route are each refused: {errors:?}");
        assert!(errors.iter().all(|e| e.message.contains("`Card.holder.pin`") || e.message.contains("`Card.number`")), "{card}: {errors:?}");
    }
}

/// A tool cannot answer with one either: no JSON makes the secret, in this
/// file or two files away.
#[test]
fn a_tool_cannot_answer_with_an_imported_record_that_holds_a_secret() {
    for (imports, card) in [
        ("import \"./club\" use Card", "Card"),
        ("import \"./club\" use Card as Token", "Token"),
        ("import \"./club\" as club", "club.Card"),
    ] {
        let main = format!("{imports}\n\ntool fetch() -> {card}\n\nagent main() -> Int:\n    return 1\n");
        let errors = try_compile(&main).err().unwrap_or_else(|| panic!("{card}: the program must not compile"));
        let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
        assert_eq!(codes, ["E0120"], "{card}: {errors:?}");
        let some_answer = format!("{imports}\n\ntool fetch() -> Option<{card}>\n\nagent main() -> Int:\n    return 1\n");
        assert!(try_compile(&some_answer).is_ok(), "{card}: `None` works, so it is only warned about");
    }
}
