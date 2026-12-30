//! A `Decimal` is Python's own `decimal.Decimal`, both ways, on both
//! engines (`docs/proposals/python-is-given-exact-amounts.md`).
//!
//! It once reached Python as text, so `cost * 2` repeated it: twice 12 was
//! 1212, a good `Decimal` that nothing refused. A function that returned a
//! `decimal.Decimal` failed inside Python's own `json` module.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MAIN: &str = r#"import python "./python/prices" as prices effects: pure:
    fn doubled(cost: Decimal) -> Decimal
    fn total(order: Order) -> Decimal
    fn kinds(order: Order, name: String, rates: Map<String, Decimal>, tip: Option<Decimal>) -> List<String>
    fn priced(name: String) -> Order
    fn as_text(cost: Decimal) -> Decimal
    fn thousand() -> Decimal

type Line:
    name: String
    price: Decimal
    count: Int

type Order:
    lines: List<Line>
    discount: Option<Decimal>

agent main() -> String:
    cost: Decimal = 12
    exact: Decimal = 0.10
    order = Order([Line("12", 19.90, 3), Line("tea", 0.10, 1)], Some(0.05))
    parts = [prices.doubled(cost).to_string(), prices.doubled(exact).to_string(), prices.total(order).to_string(), prices.kinds(order, "12.50", {"EUR": 1.5}, None).join(","), prices.priced("cup").lines[0].price.to_string(), prices.as_text(exact).to_string(), prices.thousand().to_string()]
    return parts.join(" | ")
"#;

const PRICES: &str = r#"from decimal import Decimal


def doubled(cost):
    return cost * 2


def total(order):
    return sum(line["price"] * line["count"] for line in order["lines"]) - order["discount"]


def kinds(order, name, rates, tip):
    line = order["lines"][0]
    return [type(value).__name__ for value in (line["price"], line["name"], order["discount"], name, rates["EUR"], tip)]


def priced(name):
    return {"lines": [{"name": name, "price": Decimal("3.50"), "count": 1}], "discount": None}


def as_text(cost):
    return str(cost)


def thousand():
    return Decimal("1E+3")
"#;

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn run(dir: &Path, command: &mut Command) -> Output {
    for name in ["PYTHONPATH", "CORVID_PYTHON_PLUGIN", "CORVID_PYTHON_LIBRARY", "CORVID_RUNTIME_STATICLIB_OVERRIDE"] {
        command.env_remove(name);
    }
    command.current_dir(dir).stdin(Stdio::null()).output().unwrap()
}

#[test]
fn python_works_on_exact_amounts_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("main.cor"), MAIN).unwrap();
    fs::create_dir_all(root.join("python")).unwrap();
    fs::write(root.join("python/prices.py"), PRICES).unwrap();
    fs::write(root.join("corvid.toml"), "[python]\nlibrary = \"found\"\n").unwrap();
    let corvid = env!("CARGO_BIN_EXE_corvid");

    let interpreted = run(root, Command::new(corvid).args(["run", "--target", "interp", "main.cor"]));
    let built = run(root, Command::new(corvid).args(["build", "main.cor"]));
    assert!(built.status.success(), "build: {}", said(&built));
    let native = run(root, &mut Command::new(root.join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" })));

    let (stdout, answer) = (String::from_utf8_lossy(&interpreted.stdout).into_owned(), said(&interpreted));
    assert!(interpreted.status.success(), "{answer}");
    let parts: Vec<&str> = stdout.trim().split(" | ").collect();
    // Twice 12 is 24, and twice 0.10 keeps its places.
    assert_eq!(parts[0..2], ["24", "0.20"], "{answer}");
    // 3 x 19.90 + 1 x 0.10 - 0.05, with no digit of a Float's.
    assert_eq!(parts[2], "59.75", "{answer}");
    // Only amounts are amounts: a name that looks like one is text.
    assert_eq!(parts[3], "Decimal,str,Decimal,str,Decimal,NoneType", "{answer}");
    assert_eq!(parts[4..6], ["3.50", "0.10"], "a returned amount is read, and so is its text: {answer}");
    // An amount written with an exponent is its digits.
    assert_eq!(parts[6], "1000", "{answer}");
    assert_eq!(String::from_utf8_lossy(&native.stdout), stdout, "the built program: {}", said(&native));
}
