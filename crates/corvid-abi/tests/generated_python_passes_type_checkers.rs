//! The generated Python client passes the type checkers a Python team
//! runs: `mypy --strict` and pyright, with nothing reported inside the
//! generated file. A team that saw errors there first would not see the
//! ones a changed Corvid program causes in its own code.
//!
//! The checkers are Python packages (`pip install mypy pyright`). Without
//! them the test says it is skipping, unless
//! `CORVID_REQUIRE_PYTHON_TYPE_CHECKERS` is set, which CI does so that a
//! missing checker fails instead of passing unseen.

use corvid_abi::app_contract::{effect_decls_of, emit_application_contract, ContractOptions};
use corvid_abi::sdk_gen::{emit_sdk, SdkLanguage};
use corvid_types::effects::EffectRegistry;
use std::process::Command;

/// Records, a sum type, a `Result`, both kinds of map and a write
/// conflict, sent and returned by actions and by each kind of route.
const EVERY_SHAPE: &str = r#"
public type Line:
    sku: String
    quantity: Int
    note: Option<String>

public type Shipment:
    | Pending
    | Shipped(carrier: String, days: Int)

public type Order:
    id: Int
    lines: List<Line>
    tags: Map<String, Int>
    codes: Map<Int, String>
    shipment: Shipment
    outcome: Result<Int, String>
    weight: Float
    gift: Bool
    conflict: Conflict<Line>

public type Filter:
    term: String

action place(order: Order) -> Order requires anyone:
    return order

action lend(days: Int, note: String) -> Result<Int, String> requires anyone:
    return Ok(days)

type Name:
    text: String where len_between(2, 60)

action rename(name: String) -> Result<String, Refused> requires anyone:
    return Name.text.check(name)

agent changes() -> Stream<Line>:
    yield Line("a", 1, None)

action follow() -> Stream<Line> requires anyone:
    return changes()

traces: none

server shop:
    route GET "/orders/{id: Int}" query Filter -> json Line:
        return Line(query.term, path.id, None)

    route POST "/show" form Filter -> html:
        return body.term

    route GET "/changes" -> json Stream<Line>:
        return changes()
"#;

const A_TENSOR: &str = r#"
public type Reading:
    label: String
    values: Tensor<Float32, [batch, 2]>
    ids: Tensor<Int64, [n]>

public agent echo(reading: Reading) -> Reading:
    return reading
"#;

/// Code that uses the client the way a script does. It must pass too, so
/// the types the client gives are ones a caller can work with.
const CALLER: &str = r#"
from models import Conflict, CorvidClient, CorvidHTTPError, Err, Filter, Line, Order, Shipment

client = CorvidClient("http://127.0.0.1:8080")
granted = CorvidClient("http://127.0.0.1:8080", grant="cdg_example")
line = Line(sku="a", quantity=1, note=None)
order = Order(
    id=1, lines=[line], tags={"x": 1}, codes={1: "one"},
    shipment=Shipment.Shipped("post", 3), outcome=Err("late"),
    weight=2.5, gift=False, conflict=Conflict.Taken(line),
)
placed: Order = client.place(order)
if isinstance(placed.shipment, Shipment.Shipped):
    days: int = placed.shipment.days
found: Line = client.get_orders_id(path_id=1, query=Filter(term="a"))
try:
    renamed: str = client.rename("a").value
except CorvidHTTPError as error:
    beside: dict[str, str] = {refused.path: refused.message for refused in error.refused}
for change in client.follow():
    sku: str = change.sku
"#;

fn models(source: &str) -> String {
    let tokens = corvid_syntax::lex(source).expect("lex");
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "parse: {errors:?}");
    let resolved = corvid_resolve::resolve(&file);
    let checked = corvid_types::typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
    let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
    let options = ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None };
    let contract = emit_application_contract(&file, &resolved, &checked, &registry, &options);
    emit_sdk(&contract, SdkLanguage::Python).unwrap().remove(0).contents
}

/// A Python that has `module`, or `None` when none on the PATH does.
fn python_with(module: &str) -> Option<Vec<&'static str>> {
    let found = [vec!["python"], vec!["python3"], vec!["py", "-3"]].into_iter().find(|python| {
        Command::new(python[0]).args(&python[1..]).args(["-m", module, "--version"]).output().is_ok_and(|out| out.status.success())
    });
    if found.is_none() {
        assert!(
            std::env::var_os("CORVID_REQUIRE_PYTHON_TYPE_CHECKERS").is_none(),
            "no Python on the PATH has {module}; install it with `python -m pip install {module}`"
        );
        eprintln!("skipping: no Python on the PATH has {module}");
    }
    found
}

/// Run `module` over the generated file, and a caller of it when given.
fn passes(module: &str, flags: &[&str], source: &str, caller: Option<&str>) {
    let Some(python) = python_with(module) else { return };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("models.py"), models(source)).unwrap();
    let mut files = vec!["models.py"];
    if let Some(caller) = caller {
        std::fs::write(dir.path().join("caller.py"), caller).unwrap();
        files.push("caller.py");
    }
    let checked = Command::new(python[0]).args(&python[1..]).args(["-m", module]).args(flags).args(files).current_dir(dir.path()).output().unwrap();
    assert!(checked.status.success(), "{module}:\n{}{}", String::from_utf8_lossy(&checked.stdout), String::from_utf8_lossy(&checked.stderr));
}

#[test]
fn mypy_strict_reports_nothing_in_a_generated_client_or_its_caller() {
    passes("mypy", &["--strict"], EVERY_SHAPE, Some(CALLER));
}

#[test]
fn mypy_strict_reports_nothing_in_a_client_with_a_tensor() {
    passes("mypy", &["--strict"], A_TENSOR, None);
}

#[test]
fn pyright_reports_nothing_in_a_generated_client_or_its_caller() {
    passes("pyright", &[], EVERY_SHAPE, Some(CALLER));
}

#[test]
fn pyright_reports_nothing_in_a_client_with_a_tensor() {
    passes("pyright", &[], A_TENSOR, None);
}
