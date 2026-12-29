//! A value that breaks a field's or a parameter's rule stops a built
//! program with the interpreter's lines: `error:`, the rule's sentence,
//! then the file, line and source line where the value is written, in the
//! root file and in an imported module alike. A built program used to say
//! `corvid: runtime error:` and the sentence, with no place (readiness
//! 879). A rule that runs out of rounds is placed the same way.

use std::path::Path;
use std::process::{Command, Output};

/// The declarations every stop uses, in the root file and in the module.
const DECLARATIONS: &str = r#"calc valid_sku(s: String) -> Bool:
    return s.starts_with("SKU-") and s.length() == 10

public type Order:
    qty: Int where between(1, 10)
    name: String where len_between(1, 5) and not_blank
    price: Decimal where between(0.50, 20.00)
    tags: List<String> where len_between(1, 2)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    sku: String where valid_sku else "Use the format SKU-123456"

calc loops(n: Int) -> Bool:
    i = 0
    while i < n:
        i = i + 1
    return true

public type Job:
    work: Int where loops

agent page(limit: Int where between(1, 50)) -> Int:
    return limit

agent number(n: Int) -> Int:
    return n

agent text(t: String) -> String:
    return t

agent amount(d: Decimal) -> Decimal:
    return d

agent words(xs: List<String>) -> List<String>:
    return xs
"#;

/// Each stop, as the body of an agent that takes nothing and returns `Int`.
const STOPS: &[(&str, &str)] = &[
    ("int", "o = Order(number(40), \"Ann\", 1.00, [\"a\"], None, \"SKU-123456\")\n    return o.qty"),
    ("blank", "o = Order(1, text(\"   \"), 1.00, [\"a\"], None, \"SKU-123456\")\n    return o.qty"),
    ("decimal", "o = Order(1, \"Ann\", amount(25.00), [\"a\"], None, \"SKU-123456\")\n    return o.qty"),
    ("list", "o = Order(1, \"Ann\", 1.00, words([\"a\", \"b\", \"c\"]), None, \"SKU-123456\")\n    return o.qty"),
    ("option", "o = Order(1, \"Ann\", 1.00, [\"a\"], Some(number(200)), \"SKU-123456\")\n    return o.qty"),
    ("calc", "o = Order(1, \"Ann\", 1.00, [\"a\"], None, text(\"nope\"))\n    return o.qty"),
    ("parameter", "return page(number(500))"),
    ("rounds", "j = Job(number(2000000))\n    return j.work"),
];

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"rule_places\"\nversion = \"0.1.0\"\n").unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let module: String = STOPS
        .iter()
        .map(|(name, body)| format!("public agent stop_{name}() -> Int:\n    {body}\n\n"))
        .collect();
    std::fs::write(src.join("stops.cor"), format!("{DECLARATIONS}\n{module}")).unwrap();
    for (name, body) in STOPS {
        std::fs::write(src.join(format!("{name}.cor")), format!("{DECLARATIONS}\nagent main() -> Int:\n    {body}\n")).unwrap();
        std::fs::write(
            src.join(format!("imported_{name}.cor")),
            format!("import \"./stops\" use stop_{name}\n\nagent main() -> Int:\n    return stop_{name}()\n"),
        )
        .unwrap();
    }
    dir
}

fn run(dir: &Path, file: &str, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", &format!("src/{file}.cor"), "--target", target])
        .current_dir(dir)
        .output()
        .unwrap()
}

/// What a person reads: exit status and standard error, without the line
/// `corvid run` adds when it builds a native program.
fn said(output: &Output) -> (Option<i32>, String) {
    let err = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = err.lines().filter(|line| !line.starts_with('↻')).collect();
    (output.status.code(), lines.join("\n"))
}

#[test]
fn a_broken_rule_shows_its_place_alike_on_both_engines() {
    let dir = project();
    for (name, _) in STOPS {
        for (file, place) in [(name.to_string(), format!("src/{name}.cor:")), (format!("imported_{name}"), "src/stops.cor:".to_string())] {
            let interpreted = said(&run(dir.path(), &file, "interp"));
            assert_eq!(interpreted.0, Some(1), "{file} on the interpreter: {}", interpreted.1);
            assert!(interpreted.1.starts_with("error: "), "{file} on the interpreter: {}", interpreted.1);
            assert!(
                interpreted.1.lines().nth(1).is_some_and(|line| line.trim_start().starts_with(&format!("--> {place}"))),
                "{file} on the interpreter: {}",
                interpreted.1
            );
            let built = said(&run(dir.path(), &file, "native"));
            assert_eq!(built, interpreted, "{file}: a built program says what the interpreter says");
        }
    }
}
