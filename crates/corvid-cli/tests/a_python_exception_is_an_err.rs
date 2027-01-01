//! A Python function declared to return a `Result` gives its value as `Ok`
//! and an exception it raises as `Err`, under `corvid run` and `corvid
//! serve`, and a recording replays the same with the file gone
//! (`docs/proposals/a-python-exception-is-an-err.md`).
mod serve_support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MAIN: &str = r#"import python "../python/shop" as shop effects: pure:
    fn price(item: String) -> Result<Float, String>
    fn stock(item: String) -> Result<Int, String>
    fn note(item: String) -> Result<Nothing, String>

type Order:
    item: String

agent described(item: String) -> String:
    priced = match shop.price(item):
        Ok(value) -> "costs " + value.to_string()
        Err(problem) -> "no price: " + problem
    stocked = match shop.stock(item):
        Ok(count) -> count.to_string() + " left"
        Err(problem) -> "no stock: " + problem
    noted = match shop.note(item):
        Ok(_) -> "noted"
        Err(problem) -> "not noted: " + problem
    return priced + "; " + stocked + "; " + noted

agent main() -> String:
    return described("tea") + " | " + described("ink")

traces:
    location: "runs"
    keep: 24 hours

server shop_server:
    route POST "/describe" body Order -> json String:
        return described(body.item)
"#;

/// `stock` answers as a `Result` itself, in the forms a function could
/// already use: with no tag, and with a field of its own beside the tag.
const SHOP: &str = r#"class OutOfRange(Exception):
    pass

def price(item):
    if item != "tea":
        raise KeyError(item)
    return 2.5

def stock(item):
    if item == "tea":
        return {"ok": 7}
    return {"tag": "err", "err": "never sold", "asked": item}

def note(item):
    if item != "tea":
        raise OutOfRange()
"#;

const TEA: &str = "costs 2.5; 7 left; noted";
const INK: &str = "no price: KeyError: 'ink'; no stock: never sold; not noted: OutOfRange";

fn project(main: &str, shop: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in [("corvid.toml", "name = \"shop\"\nversion = \"0.1.0\"\n"), ("src/main.cor", main), ("python/shop.py", shop)] {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn corvid(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(root).env_remove("PYTHONPATH").stdin(Stdio::null());
    command
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn an_exception_is_an_err_and_a_value_is_an_ok_on_run_serve_and_replay() {
    let dir = project(MAIN, SHOP);
    let root = dir.path();
    let ran = corvid(root, &["run", "src/main.cor"]).output().unwrap();
    assert!(ran.status.success() && said(&ran).contains(&format!("{TEA} | {INK}")), "{}", said(&ran));

    let (mut server, port) = serve_support::serve_on_its_own_port(&mut corvid(root, &["serve", "src/main.cor", "--listen", "127.0.0.1:0"]));
    let answers = ["tea", "ink"].map(|item| {
        serve_support::request(port, "POST", "/describe", &serde_json::json!({ "item": item }).to_string(), &[]).map(|(status, _, body)| (status, body))
    });
    let _ = server.kill();
    let _ = server.wait();
    assert_eq!(answers, [TEA, INK].map(|text| Some((200, serde_json::json!(text)))));

    fs::remove_file(root.join("python/shop.py")).unwrap();
    let mut replayed = String::new();
    for entry in fs::read_dir(root.join("runs")).unwrap() {
        let recording = entry.unwrap().path();
        if recording.extension().is_some_and(|extension| extension == "jsonl") {
            let replay = corvid(root, &["replay", recording.to_str().unwrap()]).output().unwrap();
            assert!(replay.status.success(), "{}", said(&replay));
            replayed += &said(&replay);
        }
    }
    assert!(replayed.contains(TEA) && replayed.contains(INK), "{replayed}");
}

/// What is wrong with the program or the machine is not an answer: it
/// stops the run, whatever the function is declared to return.
#[test]
fn a_fault_in_the_program_still_stops_the_run() {
    let missing_function = SHOP.replace("def note(", "def noted(");
    let wrong_type = SHOP.replace("return 2.5", "return \"free\"");
    let not_json = SHOP.replace("return 2.5", "return object()");
    let a_set = SHOP.replace("return 2.5", "return {2.5}");
    let not_a_number = SHOP.replace("return 2.5", "return __import__('decimal').Decimal('NaN')");
    let a_float_that_is_none = SHOP.replace("return 2.5", "return float('nan')");
    let far_too_large = SHOP.replace("return 2.5", "return 10 ** 400");
    let half_a_character = SHOP.replace("return 2.5", "return chr(0xD800)");
    let half_in_a_pair = SHOP.replace("return 2.5", "return chr(0xD800) + chr(0x41)");
    let nested_too_deep = SHOP.replace("return 2.5", "return __import__('functools').reduce(lambda inner, _: [inner], range(200), 1)");
    let broken_file = format!("import no_such_module_anywhere\n{SHOP}");
    let stops = SHOP.replace("return 2.5", "raise SystemExit(3)");
    for (shop, expected) in [
        (missing_function, "has no attribute 'note'"),
        (wrong_type, "expected Float"),
        (not_json, "the function returned a value of Python's type `object`, which Corvid cannot read"),
        (a_set, "the function returned a value of Python's type `set`, which Corvid cannot read; return a list"),
        (not_a_number, "the function returned the amount NaN, which is not a number"),
        (a_float_that_is_none, "the function returned a float that is not a number (NaN) or is infinite"),
        (far_too_large, "the function returned a whole number too large for Corvid"),
        (half_in_a_pair, "the function returned text that is not valid Unicode: it holds half of a character"),
        (half_a_character, "the function returned text that is not valid Unicode: it holds half of a character"),
        (nested_too_deep, "the function returned lists or dicts nested more than 127 deep, which Corvid does not read"),
        (broken_file, "no_such_module_anywhere"),
        (stops, "SystemExit"),
    ] {
        let dir = project(MAIN, &shop);
        let ran = corvid(dir.path(), &["run", "src/main.cor"]).output().unwrap();
        assert!(!ran.status.success() && said(&ran).contains(expected), "{expected}: {}", said(&ran));
        // What was returned is told in one sentence, with none of Python's
        // lines about writing it.
        assert!(!expected.starts_with("the function returned") || !said(&ran).contains("Traceback"), "{}", said(&ran));
    }

    // With no `Result`, or an error type of the program's own, there is
    // nothing to put the words in.
    for declared in ["Float", "Result<Float, Problem>"] {
        let main = format!(
            "import python \"../python/shop\" as shop effects: pure:\n    fn price(item: String) -> {declared}\n\ntype Problem:\n    code: Int\n\nagent main() -> Int:\n    answer = shop.price(\"ink\")\n    return 1\n"
        );
        let dir = project(&main, SHOP);
        let ran = corvid(dir.path(), &["run", "src/main.cor"]).output().unwrap();
        assert!(!ran.status.success() && said(&ran).contains("KeyError"), "{declared}: {}", said(&ran));
    }
}

/// An exception that repeats a secret it was given does not hand it on: not
/// to the program, and not to the recording.
#[test]
fn a_secret_in_an_exception_is_not_in_the_err() {
    let main = r#"import "std:secrets" use secret, secrets_read

import python "../python/shop" as shop effects: pure:
    fn sign_in(key: Secret) -> Result<String, String>

agent main() -> String uses secrets_read:
    return match secret("SHOP_TEST_KEY"):
        Ok(key) -> match shop.sign_in(key):
            Ok(_) -> "signed in"
            Err(problem) -> "refused: " + problem
        Err(problem) -> problem

traces:
    location: "runs"
    keep: 24 hours
"#;
    let dir = project(main, "def sign_in(key):\n    raise ValueError(\"no account for \" + key)\n");
    let ran = corvid(dir.path(), &["run", "src/main.cor"]).env("SHOP_TEST_KEY", "plum-orchard-41").output().unwrap();
    let text = said(&ran);
    assert!(ran.status.success() && text.contains("refused: ValueError: no account for "), "{text}");
    assert!(!text.contains("plum-orchard-41"), "{text}");
    for folder in ["runs", "target/trace"] {
        for entry in fs::read_dir(dir.path().join(folder)).into_iter().flatten() {
            let path = entry.unwrap().path();
            assert!(!fs::read_to_string(&path).unwrap_or_default().contains("plum-orchard-41"), "{}", path.display());
        }
    }
}
