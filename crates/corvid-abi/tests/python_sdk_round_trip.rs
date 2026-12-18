//! The generated Python SDK reads and writes the public JSON mapping.
//!
//! Python decodes JSON in the wire shapes Corvid's encoder produces into
//! the generated models and encodes it back; the result must be the
//! same JSON. A malformed body must fail with a located error.

use corvid_abi::app_contract::{effect_decls_of, emit_application_contract, ContractOptions};
use corvid_abi::sdk_gen::{emit_sdk, SdkLanguage};
use corvid_types::effects::EffectRegistry;
use std::process::Command;

const SRC: &str = r#"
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
    gone: Conflict<Line>

public agent echo(order: Order) -> Order:
    return order
"#;

fn python() -> Option<Vec<String>> {
    let candidates: Vec<Vec<&str>> =
        if cfg!(windows) { vec![vec!["py", "-3"], vec!["python"]] } else { vec![vec!["python3"], vec!["python"]] };
    candidates.into_iter().map(|c| c.into_iter().map(String::from).collect::<Vec<_>>()).find(|c| {
        Command::new(&c[0]).args(&c[1..]).arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
    })
}

fn models() -> String {
    let tokens = corvid_syntax::lex(SRC).expect("lex");
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "parse: {errors:?}");
    let resolved = corvid_resolve::resolve(&file);
    let checked = corvid_types::typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
    let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
    let contract = emit_application_contract(
        &file,
        &resolved,
        &checked,
        &registry,
        &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None },
    );
    emit_sdk(&contract, SdkLanguage::Python).unwrap().remove(0).contents
}

const SCRIPT: &str = r#"
import json
import models

ORDER = {
    "id": 7,
    "lines": [{"sku": "a", "quantity": 2, "note": None}, {"sku": "b", "quantity": 3, "note": "gift"}],
    "tags": {"x": 1},
    "codes": [[1, "one"], [2, "two"]],
    "shipment": {"tag": "variant", "type": "Shipment", "variant": "Shipped", "fields": ["post", 3]},
    "outcome": {"tag": "ok", "ok": 40},
    "weight": 2.5,
    "gift": True,
    "conflict": {"tag": "variant", "type": "Conflict", "variant": "Taken", "fields": [{"sku": "c", "quantity": 1, "note": None}]},
    "gone": {"tag": "variant", "type": "Conflict", "variant": "Deleted", "fields": []},
}
order = models.Order.from_json(ORDER)
assert isinstance(order.shipment, models.Shipment.Shipped), order.shipment
assert order.shipment.days == 3 and order.codes[2] == "two" and isinstance(order.outcome, models.Ok)
assert isinstance(order.conflict, models.Conflict.Taken) and order.conflict.holder.sku == "c", order.conflict
assert isinstance(order.gone, models.Conflict.Deleted), order.gone
assert order.to_json() == ORDER, json.dumps(order.to_json())
changed = models.from_json({"variant": "Changed", "fields": [{"sku": "d", "quantity": 4, "note": None}]}, "Conflict<Line>")
assert isinstance(changed, models.Conflict.Changed) and changed.current.quantity == 4, changed

pending = models.Shipment.from_json({"variant": "Pending"})
assert pending.to_json() == {"tag": "variant", "type": "Shipment", "variant": "Pending", "fields": []}
assert models.to_json({}, "Map<Int, String>") == []
assert models.from_json({"tag": "err", "err": "late"}, "Result<Int, String>") == models.Err("late")

error = models.JsonError.from_json({"path": "lines[0].quantity", "expected": "Int", "found": "a string", "message": "m"})
assert error.path == "lines[0].quantity"

try:
    models.Order.from_json({**ORDER, "lines": [{"sku": "a", "quantity": "two"}]})
except models.WireError as failure:
    assert str(failure) == "at `lines[0].quantity`: expected Int, found a string", str(failure)
else:
    raise AssertionError("a wrong kind must fail")
print("ok")
"#;

#[test]
fn python_models_round_trip_the_public_json_mapping() {
    let Some(python) = python() else {
        eprintln!("skipping: no Python interpreter on PATH");
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("models.py"), models()).expect("write models");
    std::fs::write(dir.path().join("check.py"), SCRIPT).expect("write script");
    let output = Command::new(&python[0])
        .args(&python[1..])
        .arg("check.py")
        .current_dir(dir.path())
        .output()
        .expect("run python");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stdout.trim() == "ok", "stdout={stdout}\nstderr={stderr}");
}

const TENSORS: &str = r#"
public type Reading:
    label: String
    values: Tensor<Float32, [batch, 2]>
    ids: Tensor<Int64, [n]>
    mask: List<Tensor<Bool, [2]>>

public agent echo(reading: Reading) -> Reading:
    return reading
"#;

fn tensor_models() -> String {
    let tokens = corvid_syntax::lex(TENSORS).expect("lex");
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "parse: {errors:?}");
    let resolved = corvid_resolve::resolve(&file);
    let checked = corvid_types::typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
    let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
    let mut contract = emit_application_contract(
        &file,
        &resolved,
        &checked,
        &registry,
        &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None },
    );
    // A model's outputs record, as the contract declares one.
    contract.types.push(corvid_abi::app_contract::ContractType {
        name: "pair.Outputs".into(),
        fields: vec![corvid_abi::app_contract::ContractField {
            label: None,
            json_key: None,
            name: "doubled".into(),
            type_name: "Tensor<Float32, [batch, 2]>".into(),
            bounds: Default::default(),
            ui: Default::default(),
            upload: None,
        }],
        variants: Vec::new(),
    });
    emit_sdk(&contract, SdkLanguage::Python).unwrap().remove(0).contents
}

const TENSOR_SCRIPT: &str = r#"
import models

READING = {
    "label": "a",
    "values": {"element": "Float32", "shape": [1, 2], "data": [1.5, -2.0]},
    "ids": {"element": "Int64", "shape": [1], "data": ["9007199254740993"]},
    "mask": [{"element": "Bool", "shape": [2], "data": [True, False]}],
}
reading = models.Reading.from_json(READING)
assert reading.values.shape == [1, 2] and reading.values.data == [1.5, -2.0], reading.values
assert reading.ids.data == [9007199254740993] and isinstance(reading.ids.data[0], int), reading.ids
assert reading.to_json() == READING, reading.to_json()

def refused(data, expected):
    try:
        models.Reading.from_json({**READING, **data})
    except models.WireError as failure:
        assert expected in str(failure), str(failure)
    else:
        raise AssertionError(f"{data} must be refused")

refused({"values": {"element": "Float64", "shape": [1, 2], "data": [1.0, 2.0]}}, "expected `Float32`")
refused({"values": {"element": "Float32", "shape": [1, 3], "data": [1.0, 2.0, 3.0]}}, "expected a shape [batch, 2]")
refused({"values": {"element": "Float32", "shape": [1, 2], "data": [1.0]}}, "expected 2 elements")
refused({"ids": {"element": "Int64", "shape": [1], "data": [7]}}, "an Int64 as decimal text")
refused({"ids": {"element": "Int64", "shape": [1], "data": ["--7"]}}, "an Int64 as decimal text")
refused({"ids": {"element": "Int64", "shape": [1], "data": ["9223372036854775808"]}}, "out of range for Int64")

outputs = models.pair.Outputs.from_json({"doubled": {"element": "Float32", "shape": [3, 2], "data": [1, 2, 3, 4, 5, 6]}})
assert outputs.doubled.shape == [3, 2], outputs
direct = models.from_json({"element": "Int64", "shape": [2], "data": ["1", "-2"]}, "Tensor<Int64, [n]>")
assert direct.data == [1, -2], direct
print("ok")
"#;

/// The Python SDK reads and writes tensors, `Int64` elements as exact
/// `int`s, refuses a wrong element, shape, count or `Int64` form, and
/// declares a model's outputs record as `pair.Outputs`.
#[test]
fn python_models_round_trip_tensors_and_an_outputs_record() {
    let Some(python) = python() else {
        eprintln!("skipping: no Python interpreter on PATH");
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("models.py"), tensor_models()).expect("write models");
    std::fs::write(dir.path().join("check.py"), TENSOR_SCRIPT).expect("write script");
    let output = Command::new(&python[0])
        .args(&python[1..])
        .arg("check.py")
        .current_dir(dir.path())
        .output()
        .expect("run python");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stdout.trim() == "ok", "stdout={stdout}\nstderr={stderr}");
}

const RANKED: &str = r#"
public type Line:
    sku: String

public type Results:
    found: List<Ranked<Line>>

public agent search() -> Results:
    return Results([])
"#;

const RANKED_SCRIPT: &str = r#"
import models

RESULTS = {"found": [{"item": {"sku": "a"}, "score": 0.93}, {"item": {"sku": "b"}, "score": -0.25}]}
results = models.Results.from_json(RESULTS)
assert isinstance(results.found[0], models.Ranked), results.found
assert results.found[0].item.sku == "a" and results.found[1].score == -0.25, results.found
assert results.to_json() == RESULTS, results.to_json()
try:
    models.Results.from_json({"found": [{"item": {"sku": "a"}}]})
except models.WireError as failure:
    assert "found[0].score" in str(failure), str(failure)
else:
    raise AssertionError("a result without its score must fail")
print("ok")
"#;

/// The Python SDK reads a search result (embeddings E2) as `Ranked[Line]`,
/// its item and its score, writes it back, and refuses one without a score.
#[test]
fn python_models_round_trip_ranked_results() {
    let Some(python) = python() else {
        eprintln!("skipping: no Python interpreter on PATH");
        return;
    };
    let tokens = corvid_syntax::lex(RANKED).expect("lex");
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "parse: {errors:?}");
    let resolved = corvid_resolve::resolve(&file);
    let checked = corvid_types::typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
    let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
    let contract = emit_application_contract(
        &file,
        &resolved,
        &checked,
        &registry,
        &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None },
    );
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("models.py"), emit_sdk(&contract, SdkLanguage::Python).unwrap().remove(0).contents)
        .expect("write models");
    std::fs::write(dir.path().join("check.py"), RANKED_SCRIPT).expect("write script");
    let output = Command::new(&python[0])
        .args(&python[1..])
        .arg("check.py")
        .current_dir(dir.path())
        .output()
        .expect("run python");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stdout.trim() == "ok", "stdout={stdout}\nstderr={stderr}");
}
