//! A field refined by a calc, `sku: String where valid_sku`, holds its rule
//! in a built program as on the interpreter: the rule runs where a record
//! or variant is built and where the field is assigned, a refused value
//! stops the run with the same sentence, and a rule that runs too long
//! stops at the same value, because both engines count its budget in the
//! same rounds. Each program runs on the interpreter and as a built
//! binary, and the answers are compared.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::Runtime;

const RULES: &str = "\
calc valid_sku(sku: String) -> Bool:
    return sku.starts_with(\"SKU-\") and sku.length() == 10

calc positive(n: Int) -> Bool:
    return n > 0

type Order:
    sku: String where valid_sku else \"Use the format SKU-123456\"
    quantity: Int where positive

choice Delivery:
    Pickup(code: String where valid_sku)
    Courier(stops: Int where positive)

agent given(text: String) -> String:
    return text

agent number(n: Int) -> Int:
    return n

calc inc(n: Int) -> Int:
    return n + 1

calc spends(n: Int) -> Bool:
    i = 0
    while i < n:
        i = i + 1
    lifted = [1, 2, 3].map(x -> x + 1)
    named = [1, 2, 3].map(inc)
    kept = [1, 2, 3, 4].filter(x -> x > 2)
    words = [\"a\", \"b\"].map(s -> s + \"!\")
    return lifted.length() + named.length() + kept.length() + words.length() == 10

calc down(n: Int) -> Bool:
    if n == 0:
        return true
    return down(n - 1)

calc nests(n: Int) -> Bool:
    return down(n)

type Job:
    work: Int where spends

type Tree:
    depth: Int where nests

";

/// What `main` answers on the interpreter (its text, or the error), and
/// what the built binary printed, whether it succeeded, and its stderr.
/// The interpreter runs on a stack the size the command line gives it.
async fn both_ways(main: &str) -> (Result<String, String>, (bool, String, String)) {
    let source = format!("{RULES}{main}");
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).expect("write");
    // The standard library, for a program that imports it.
    let std_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    std::fs::create_dir(dir.path().join("std")).expect("std dir");
    for entry in std::fs::read_dir(&std_dir).expect("std") {
        let entry = entry.expect("std entry");
        if entry.file_type().expect("type").is_file() {
            std::fs::copy(entry.path(), dir.path().join("std").join(entry.file_name())).expect("copy std");
        }
    }
    let ir = compile_to_ir_with_config_at_path(&source, &path, None).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let interpreted = {
        let ir = ir.clone();
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
                    run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build())
                        .await
                        .map(|value| match value {
                            corvid_vm::Value::String(text) => text.to_string(),
                            other => panic!("main answers text, not {other:?}"),
                        })
                        .map_err(|error| error.to_string())
                })
            })
            .unwrap()
            .join()
            .unwrap()
    };
    corvid_driver::native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).env("CORVID_DEBUG_ALLOC", "1").output().expect("runs");
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (interpreted, (output.status.success(), stdout, String::from_utf8_lossy(&output.stderr).to_string()))
}

/// Both answer the same text.
async fn same_answer(main: &str) -> String {
    let (interpreted, (succeeded, printed, stderr)) = both_ways(main).await;
    let interpreted = interpreted.unwrap_or_else(|error| panic!("the interpreter answers: {error}"));
    assert!(succeeded, "the built binary answers: stderr={stderr}");
    assert_eq!(printed, interpreted, "the built binary's answer");
    interpreted
}

/// Both stop the run with `sentence`.
async fn both_stop(main: &str, sentence: &str) {
    let (interpreted, (succeeded, printed, stderr)) = both_ways(main).await;
    let refused = interpreted.expect_err("the interpreter stops the run");
    assert!(refused.contains(sentence), "the interpreter said: {refused}");
    assert!(!succeeded, "the built binary stops: printed {printed}");
    // As the interpreter shows a run error: `error:`, the sentence, and
    // where the value is written.
    assert!(stderr.starts_with(&format!("error: {sentence}")), "the built binary said: {stderr}");
    assert!(stderr.lines().nth(1).is_some_and(|line| line.trim_start().starts_with("--> ")), "the built binary names its place: {stderr}");
}

fn main_returning(body: &str) -> String {
    format!("agent main() -> String:\n{body}")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_value_the_rule_accepts_is_built_on_both() {
    let answer = same_answer(&main_returning(
        "    order = Order(given(\"SKU-123456\"), number(2))
    named = Order { quantity: number(3), sku: given(\"SKU-654321\") }
    later = Order { quantity: number(5), ..order }
    later.sku = given(\"SKU-111111\")
    pickup = Pickup(given(\"SKU-222222\"))
    return order.to_json() + \" \" + named.sku + \" \" + later.to_json() + \" \" + match pickup:
        Pickup(code) -> code
        Courier(stops) -> \"courier\"
",
    ))
    .await;
    assert!(answer.contains("SKU-111111"), "{answer}");
}

/// A refused value stops the run with the author's message, or the stated
/// default without one, wherever it is built or assigned.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_value_stops_both_with_the_same_sentence() {
    let with_message = "`Order.sku`: Use the format SKU-123456 (this value is \"x\", which `valid_sku` refuses)";
    both_stop(&main_returning("    order = Order(given(\"x\"), number(2))\n    return order.sku\n"), with_message).await;
    both_stop(&main_returning("    order = Order { sku: given(\"x\"), quantity: number(2) }\n    return order.sku\n"), with_message).await;
    both_stop(
        &main_returning("    order = Order(given(\"SKU-123456\"), number(2))\n    order.sku = given(\"x\")\n    return order.sku\n"),
        with_message,
    )
    .await;
    let without = "`Order.quantity` must satisfy `positive`, and this value does not: 0";
    both_stop(&main_returning("    order = Order(given(\"SKU-123456\"), number(0))\n    return order.sku\n"), without).await;
    both_stop(
        &main_returning("    base = Order(given(\"SKU-123456\"), number(2))\n    order = Order { quantity: number(-4), ..base }\n    return order.sku\n"),
        "`Order.quantity` must satisfy `positive`, and this value does not: -4",
    )
    .await;
    both_stop(
        &main_returning("    stop = Courier(number(0))\n    return \"built\"\n"),
        "`Courier.stops` must satisfy `positive`, and this value does not: 0",
    )
    .await;
    // Every argument is evaluated before any rule runs, and the rules run
    // in the order the fields are declared: the first refused field names
    // the stop on both.
    both_stop(
        &main_returning("    order = Order(given(\"x\"), number(0))\n    return order.sku\n"),
        with_message,
    )
    .await;
}

/// A rule has a million rounds on both: its own body, each pass of a
/// loop, each lambda called and each calc entered, whether the compiler
/// wrote the list method out as a loop or handed it to the runtime. The
/// rule `spends` uses 13 rounds besides its loop's passes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rule_runs_out_of_rounds_at_the_same_value_on_both() {
    let passes = 1_000_000 - 13;
    same_answer(&main_returning(&format!("    job = Job(number({passes}))\n    return \"done\"\n"))).await;
    both_stop(
        &main_returning(&format!("    job = Job(number({}))\n    return \"done\"\n", passes + 1)),
        "`Job.work`: the rule `spends` did not finish for this value: it needs more than 1000000 steps, or nests more than 16 calls",
    )
    .await;
}

/// A rule nests sixteen calls to a calc on both, and stops at the
/// seventeenth.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rule_nests_sixteen_calls_on_both() {
    same_answer(&main_returning("    tree = Tree(number(15))\n    return \"grown\"\n")).await;
    both_stop(
        &main_returning("    tree = Tree(number(16))\n    return \"grown\"\n"),
        "`Tree.depth`: the rule `nests` did not finish for this value: it needs more than 1000000 steps, or nests more than 16 calls",
    )
    .await;
}

/// A refused value that holds a `Secret` shows it as `<redacted>` on
/// both: a refusal is read by a person, and never holds a secret's text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_value_never_shows_a_secret() {
    let main = "\
import \"./std/crypto\" use random_token

type Login:
    user: String
    key: Secret

calc named(login: Login) -> Bool:
    return login.user.length() > 0

type Session:
    login: Login where named

agent main() -> String:
    held = Session(Login(given(\"\"), random_token(16)))
    return \"built\"
";
    both_stop(main, "`Session.login` must satisfy `named`, and this value does not: {\"key\":\"<redacted>\",\"user\":\"\"}").await;
}

/// `from_json` cannot run a calc rule yet on either engine, so both refuse
/// every value of a rule-checked field alike, saying so: the program builds
/// for native code and answers as the interpreter does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn from_json_refuses_a_rule_checked_field_alike_on_both() {
    let answer = same_answer(&main_returning(
        "    good = Order.from_json(given(\"{\\\"sku\\\":\\\"SKU-123456\\\",\\\"quantity\\\":2}\"))
    strict = Order.from_json_strict(given(\"{\\\"sku\\\":\\\"x\\\",\\\"quantity\\\":2}\"))
    first = match good:
        Ok(order) -> order.sku
        Err(problem) -> problem.message
    second = match strict:
        Ok(order) -> order.sku
        Err(problem) -> problem.path + \" \" + problem.found
    return first + \" | \" + second
",
    ))
    .await;
    assert!(answer.contains("a value the calc `valid_sku` accepts, which decoding cannot check yet"), "{answer}");
}

/// A calc rule on a `Float` field and on a `Bool` field: the built program
/// hands the runtime the number and the yes-or-no as it hands it any
/// value, so a value the rule accepts is built and one it refuses stops
/// with the same sentence, as on the interpreter. Such a field once did
/// not build.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rule_on_a_float_or_a_bool_holds_on_both() {
    const READING: &str = "calc fraction(x: Float) -> Bool:
    return x >= 0.0 and x <= 1.0

calc agreed(yes: Bool) -> Bool:
    return yes

type Reading:
    share: Float where fraction
    signed: Bool where agreed

agent amount(x: Float) -> Float:
    return x

agent answer(yes: Bool) -> Bool:
    return yes

";
    let answer = same_answer(&format!("{READING}{}", main_returning("    reading = Reading(amount(0.25), answer(true))\n    return reading.share.to_string() + \" \" + reading.signed.to_string()\n"))).await;
    assert_eq!(answer, "0.25 true");
    both_stop(
        &format!("{READING}{}", main_returning("    reading = Reading(amount(1.5), answer(true))\n    return reading.share.to_string()\n")),
        "`Reading.share` must satisfy `fraction`, and this value does not: 1.5",
    )
    .await;
    both_stop(
        &format!("{READING}{}", main_returning("    reading = Reading(amount(0.5), answer(false))\n    return reading.share.to_string()\n")),
        "`Reading.signed` must satisfy `agreed`, and this value does not: false",
    )
    .await;
}
