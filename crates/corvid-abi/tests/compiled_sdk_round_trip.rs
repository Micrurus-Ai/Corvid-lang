//! The generated Kotlin and Swift SDKs compile and read and write the
//! public JSON mapping.
//!
//! Each test compiles the generated models with a small program that
//! decodes JSON in the wire shapes Corvid's encoder produces, encodes it
//! back, and requires the same JSON; a malformed body must fail. The
//! toolchains are found through `CORVID_KOTLINC` with
//! `CORVID_KOTLIN_CLASSPATH` (the kotlinx-serialization core and json
//! jars) and `CORVID_SWIFTC`, or on `PATH`. A test without its toolchain
//! reports that it skipped.

use corvid_abi::app_contract::{effect_decls_of, emit_application_contract, ContractOptions};
use corvid_abi::sdk_gen::{emit_sdk, SdkLanguage};
use corvid_types::effects::EffectRegistry;
use std::path::{Path, PathBuf};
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

/// The wire JSON the programs decode and must encode back.
const ORDER: &str = r#"{"id": 7, "lines": [{"sku": "a", "quantity": 2, "note": null}, {"sku": "b", "quantity": 3, "note": "gift"}], "tags": {"x": 1}, "codes": [[2, "two"]], "shipment": {"tag": "variant", "type": "Shipment", "variant": "Shipped", "fields": ["post", 3]}, "outcome": {"tag": "ok", "ok": 40}, "weight": 2.5, "gift": true, "conflict": {"tag": "variant", "type": "Conflict", "variant": "Taken", "fields": [{"sku": "c", "quantity": 1, "note": null}]}, "gone": {"tag": "variant", "type": "Conflict", "variant": "Deleted", "fields": []}}"#;
const PENDING: &str = r#"{"tag": "variant", "type": "Shipment", "variant": "Pending", "fields": []}"#;
const BROKEN: &str = r#"{"id": 7, "lines": [{"sku": "a", "quantity": "two"}], "tags": {}, "codes": [], "shipment": {"variant": "Pending"}, "outcome": {"ok": 1}, "weight": 1.0, "gift": false, "conflict": {"tag": "variant", "type": "Conflict", "variant": "Taken", "fields": [{"sku": "c", "quantity": 1, "note": null}]}, "gone": {"tag": "variant", "type": "Conflict", "variant": "Deleted", "fields": []}}"#;

fn models(language: SdkLanguage) -> String {
    emit_sdk(&contract_of(SRC), language).unwrap().remove(0).contents
}

fn contract_of(src: &str) -> corvid_abi::app_contract::ApplicationContract {
    let tokens = corvid_syntax::lex(src).expect("lex");
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "parse: {errors:?}");
    let resolved = corvid_resolve::resolve(&file);
    let checked = corvid_types::typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
    let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
    emit_application_contract(
        &file,
        &resolved,
        &checked,
        &registry,
        &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None },
    )
}

/// Tensors, and a model's outputs record as the contract declares one.
const TENSORS: &str = r#"
public type Reading:
    label: String
    values: Tensor<Float32, [batch, 2]>
    ids: Tensor<Int64, [n]>
    mask: List<Tensor<Bool, [2]>>

public agent echo(reading: Reading) -> Reading:
    return reading
"#;

const READING: &str = r#"{"label": "a", "values": {"element": "Float32", "shape": [1, 2], "data": [1.5, -2.0]}, "ids": {"element": "Int64", "shape": [1], "data": ["9007199254740993"]}, "mask": [{"element": "Bool", "shape": [2], "data": [true, false]}]}"#;
const WRONG_ELEMENT: &str = r#"{"label": "a", "values": {"element": "Float64", "shape": [1, 2], "data": [1.5, -2.0]}, "ids": {"element": "Int64", "shape": [1], "data": ["1"]}, "mask": []}"#;
const OUTPUTS: &str = r#"{"doubled": {"element": "Float32", "shape": [1, 2], "data": [2.0, 4.0]}}"#;

fn tensor_contract() -> corvid_abi::app_contract::ApplicationContract {
    let mut contract = contract_of(TENSORS);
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
    contract
}

/// A tool from its environment variable, else `name` if it runs.
fn tool(variable: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(variable) {
        return Some(PathBuf::from(path));
    }
    let probe = Command::new(name).arg("-version").output().ok()?;
    probe.status.success().then(|| PathBuf::from(name))
}

#[track_caller]
fn run(command: &mut Command, what: &str) -> String {
    let output = command.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{what} failed:\nstdout={stdout}\nstderr={}", String::from_utf8_lossy(&output.stderr));
    stdout
}

fn write(dir: &Path, name: &str, contents: &str) {
    std::fs::write(dir.join(name), contents).expect("write source");
}

#[test]
fn kotlin_models_compile_and_round_trip_the_public_json_mapping() {
    let (Some(kotlinc), Some(classpath)) = (tool("CORVID_KOTLINC", "kotlinc"), std::env::var_os("CORVID_KOTLIN_CLASSPATH")) else {
        eprintln!("skipping: set CORVID_KOTLINC and CORVID_KOTLIN_CLASSPATH to compile the Kotlin SDK");
        return;
    };
    let classpath = classpath.to_string_lossy().into_owned();
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "Models.kt", &models(SdkLanguage::Kotlin));
    write(
        dir.path(),
        "Check.kt",
        &format!(
            r####"import kotlinx.serialization.json.Json

fun main() {{
    val order = Order.fromJson("""{ORDER}""")
    val shipment = order.shipment
    check(shipment is Shipment.Shipped && shipment.days == 3L) {{ "shipment: $shipment" }}
    val conflict = order.conflict
    check(conflict is CorvidConflict.Taken && conflict.holder.sku == "c") {{ "conflict: $conflict" }}
    check(order.gone == CorvidConflict.Deleted) {{ "gone: ${{order.gone}}" }}
    check(order.codes[2L] == "two" && order.outcome is CorvidResult.Ok) {{ "order: $order" }}
    check(Json.parseToJsonElement(order.toJson()) == Json.parseToJsonElement("""{ORDER}""")) {{ "round trip: ${{order.toJson()}}" }}
    check(Json.parseToJsonElement(Shipment.fromJson("""{{"variant": "Pending"}}""").toJson()) == Json.parseToJsonElement("""{PENDING}"""))
    val failed = runCatching {{ Order.fromJson("""{BROKEN}""") }}
    check(failed.isFailure) {{ "a wrong kind must fail" }}
    println("ok")
}}
"####
        ),
    );
    let jar = dir.path().join("check.jar");
    run(
        Command::new(&kotlinc)
            .args(["-cp", &classpath, "-include-runtime", "-d"])
            .arg(&jar)
            .args(["Models.kt", "Check.kt"])
            .current_dir(dir.path()),
        "kotlinc",
    );
    let separator = if cfg!(windows) { ";" } else { ":" };
    let stdout = run(
        Command::new(std::env::var_os("CORVID_JAVA").unwrap_or_else(|| "java".into()))
            .arg("-cp")
            .arg(format!("{}{separator}{classpath}", jar.display()))
            .arg("CheckKt")
            .current_dir(dir.path()),
        "java",
    );
    assert_eq!(stdout.trim(), "ok");
}

#[test]
fn swift_models_compile_and_round_trip_the_public_json_mapping() {
    let Some(swiftc) = tool("CORVID_SWIFTC", "swiftc") else {
        eprintln!("skipping: set CORVID_SWIFTC to compile the Swift SDK");
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "Models.swift", &models(SdkLanguage::Swift));
    write(
        dir.path(),
        "main.swift",
        &format!(
            r####"import Foundation

func json(_ text: String) -> Data {{ text.data(using: .utf8)! }}
func same(_ a: Data, _ b: Data) throws -> Bool {{
    let left = try JSONSerialization.jsonObject(with: a) as! NSDictionary
    let right = try JSONSerialization.jsonObject(with: b) as! NSDictionary
    return left.isEqual(to: right as! [AnyHashable: Any])
}}

let order = try JSONDecoder().decode(Order.self, from: json(#"{ORDER}"#))
guard case let .shipped(_, days) = order.shipment, days == 3 else {{ fatalError("shipment: \(order.shipment)") }}
guard case let .taken(holder) = order.conflict, holder.sku == "c" else {{ fatalError("conflict: \(order.conflict)") }}
guard case .deleted = order.gone else {{ fatalError("gone: \(order.gone)") }}
guard order.codes.value[2] == "two", case .ok(40) = order.outcome else {{ fatalError("order") }}
let encoded = try JSONEncoder().encode(order)
guard try same(encoded, json(#"{ORDER}"#)) else {{ fatalError("round trip: \(String(data: encoded, encoding: .utf8)!)") }}
let pending = try JSONEncoder().encode(try JSONDecoder().decode(Shipment.self, from: json(#"{{"variant": "Pending"}}"#)))
guard try same(pending, json(#"{PENDING}"#)) else {{ fatalError("pending: \(String(data: pending, encoding: .utf8)!)") }}
if (try? JSONDecoder().decode(Order.self, from: json(#"{BROKEN}"#))) != nil {{ fatalError("a wrong kind must fail") }}
print("ok")
"####
        ),
    );
    let binary = dir.path().join("check");
    run(
        Command::new(&swiftc).args(["Models.swift", "main.swift", "-o"]).arg(&binary).current_dir(dir.path()),
        "swiftc",
    );
    let stdout = run(&mut Command::new(&binary), "swift program");
    assert_eq!(stdout.trim(), "ok");
}

/// The Swift SDK reads and writes tensors, `Int64` data as exact text,
/// refuses a tensor of another element, a shape that does not meet the
/// declared sizes, a wrong count or `Int64` data out of range, as Python
/// and Kotlin do, and declares a model's outputs
/// record as `pair.Outputs`.
#[test]
fn swift_models_round_trip_tensors_and_an_outputs_record() {
    let Some(swiftc) = tool("CORVID_SWIFTC", "swiftc") else {
        eprintln!("skipping: set CORVID_SWIFTC to compile the Swift SDK");
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "Models.swift", &emit_sdk(&tensor_contract(), SdkLanguage::Swift).unwrap().remove(0).contents);
    write(
        dir.path(),
        "main.swift",
        &format!(
            r####"import Foundation

func json(_ text: String) -> Data {{ text.data(using: .utf8)! }}
func same(_ a: Data, _ b: Data) throws -> Bool {{
    let left = try JSONSerialization.jsonObject(with: a) as! NSDictionary
    let right = try JSONSerialization.jsonObject(with: b) as! NSDictionary
    return left.isEqual(to: right as! [AnyHashable: Any])
}}

let reading = try JSONDecoder().decode(Reading.self, from: json(#"{READING}"#))
guard reading.values.shape == [1, 2], reading.values.data == [1.5, -2.0] else {{ fatalError("values: \(reading.values)") }}
guard reading.ids.data == ["9007199254740993"], reading.mask[0].data == [true, false] else {{ fatalError("ids: \(reading.ids)") }}
let encoded = try JSONEncoder().encode(reading)
guard try same(encoded, json(#"{READING}"#)) else {{ fatalError("round trip: \(String(data: encoded, encoding: .utf8)!)") }}
func refused(_ text: String, _ expected: String) {{
    do {{
        _ = try JSONDecoder().decode(Reading.self, from: json(text))
        fatalError("expected a refusal naming `\(expected)`, but it read")
    }} catch {{
        guard String(describing: error).contains(expected) else {{ fatalError("expected a refusal naming `\(expected)`, got \(error)") }}
    }}
}}
let original = #"{READING}"#
refused(#"{WRONG_ELEMENT}"#, "expected `Float32`")
refused(original.replacingOccurrences(of: "[1, 2], \"data\": [1.5, -2.0]", with: "[1, 3], \"data\": [1.5, -2.0, 3.0]"), "expected a shape [batch, 2]")
refused(original.replacingOccurrences(of: "\"shape\": [1, 2]", with: "\"shape\": [2]"), "expected a shape [batch, 2]")
refused(original.replacingOccurrences(of: "[1.5, -2.0]", with: "[1.5]"), "expected 2 elements")
refused(original.replacingOccurrences(of: "[\"9007199254740993\"]", with: "[\"9223372036854775808\"]"), "an Int64 as decimal text")
refused(original.replacingOccurrences(of: "[\"9007199254740993\"]", with: "[\"+7\"]"), "an Int64 as decimal text")
let outputs: pair.Outputs = try JSONDecoder().decode(pair.Outputs.self, from: json(#"{OUTPUTS}"#))
guard outputs.doubled.data == [2.0, 4.0] else {{ fatalError("outputs: \(outputs)") }}
print("ok")
"####
        ),
    );
    let binary = dir.path().join("check");
    run(
        Command::new(&swiftc).args(["Models.swift", "main.swift", "-o"]).arg(&binary).current_dir(dir.path()),
        "swiftc",
    );
    let stdout = run(&mut Command::new(&binary), "swift program");
    assert_eq!(stdout.trim(), "ok");
}

/// A search result (embeddings E2), as the program sends it.
const RANKED_SRC: &str = "public type Line:\n    sku: String\n\npublic type Results:\n    found: List<Ranked<Line>>\n\npublic agent search() -> Results:\n    return Results([])\n";
const RESULTS: &str = r#"{"found": [{"item": {"sku": "a"}, "score": 0.93}, {"item": {"sku": "b"}, "score": -0.25}]}"#;

/// The Swift SDK reads a search result as `CorvidRanked<Line>`, its item
/// and its score, writes it back, and refuses one without a score.
#[test]
fn swift_models_round_trip_ranked_results() {
    let Some(swiftc) = tool("CORVID_SWIFTC", "swiftc") else {
        eprintln!("skipping: set CORVID_SWIFTC to compile the Swift SDK");
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "Models.swift", &emit_sdk(&contract_of(RANKED_SRC), SdkLanguage::Swift).unwrap().remove(0).contents);
    write(
        dir.path(),
        "main.swift",
        &format!(
            r####"import Foundation

func json(_ text: String) -> Data {{ text.data(using: .utf8)! }}
func same(_ a: Data, _ b: Data) throws -> Bool {{
    let left = try JSONSerialization.jsonObject(with: a) as! NSDictionary
    let right = try JSONSerialization.jsonObject(with: b) as! NSDictionary
    return left.isEqual(to: right as! [AnyHashable: Any])
}}

let results = try JSONDecoder().decode(Results.self, from: json(#"{RESULTS}"#))
let first: CorvidRanked<Line> = results.found[0]
guard first.item.sku == "a", first.score == 0.93, results.found[1].score == -0.25 else {{ fatalError("results: \(results)") }}
let encoded = try JSONEncoder().encode(results)
guard try same(encoded, json(#"{RESULTS}"#)) else {{ fatalError("round trip: \(String(data: encoded, encoding: .utf8)!)") }}
if (try? JSONDecoder().decode(Results.self, from: json(#"{{"found": [{{"item": {{"sku": "a"}}}}]}}"#))) != nil {{ fatalError("a result without its score must fail") }}
print("ok")
"####
        ),
    );
    let binary = dir.path().join("check");
    run(
        Command::new(&swiftc).args(["Models.swift", "main.swift", "-o"]).arg(&binary).current_dir(dir.path()),
        "swiftc",
    );
    let stdout = run(&mut Command::new(&binary), "swift program");
    assert_eq!(stdout.trim(), "ok");
}

/// The Kotlin SDK reads a search result as `CorvidRanked<Line>`, its item
/// and its score, writes it back, and refuses one without a score.
#[test]
fn kotlin_models_round_trip_ranked_results() {
    let (Some(kotlinc), Some(classpath)) = (tool("CORVID_KOTLINC", "kotlinc"), std::env::var_os("CORVID_KOTLIN_CLASSPATH")) else {
        eprintln!("skipping: set CORVID_KOTLINC and CORVID_KOTLIN_CLASSPATH to compile the Kotlin SDK");
        return;
    };
    let classpath = classpath.to_string_lossy().into_owned();
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "Models.kt", &emit_sdk(&contract_of(RANKED_SRC), SdkLanguage::Kotlin).unwrap().remove(0).contents);
    write(
        dir.path(),
        "Check.kt",
        &format!(
            r####"import kotlinx.serialization.json.Json

fun main() {{
    val results = Results.fromJson("""{RESULTS}""")
    val first: CorvidRanked<Line> = results.found[0]
    check(first.item.sku == "a" && first.score == 0.93 && results.found[1].score == -0.25) {{ "results: $results" }}
    check(Json.parseToJsonElement(results.toJson()) == Json.parseToJsonElement("""{RESULTS}""")) {{ "round trip: ${{results.toJson()}}" }}
    val failed = runCatching {{ Results.fromJson("""{{"found": [{{"item": {{"sku": "a"}}}}]}}""") }}
    check(failed.isFailure) {{ "a result without its score must fail" }}
    println("ok")
}}
"####
        ),
    );
    let jar = dir.path().join("check.jar");
    run(
        Command::new(&kotlinc)
            .args(["-cp", &classpath, "-include-runtime", "-d"])
            .arg(&jar)
            .args(["Models.kt", "Check.kt"])
            .current_dir(dir.path()),
        "kotlinc",
    );
    let separator = if cfg!(windows) { ";" } else { ":" };
    let stdout = run(
        Command::new(std::env::var_os("CORVID_JAVA").unwrap_or_else(|| "java".into()))
            .arg("-cp")
            .arg(format!("{}{separator}{classpath}", jar.display()))
            .arg("CheckKt")
            .current_dir(dir.path()),
        "java",
    );
    assert_eq!(stdout.trim(), "ok");
}

/// The Kotlin SDK reads and writes tensors, `Int64` data as an exact
/// `Long`, refuses a wrong element, shape, count or `Int64` form, and
/// declares a model's outputs record as `pair.Outputs`.
#[test]
fn kotlin_models_round_trip_tensors_and_an_outputs_record() {
    let (Some(kotlinc), Some(classpath)) = (tool("CORVID_KOTLINC", "kotlinc"), std::env::var_os("CORVID_KOTLIN_CLASSPATH")) else {
        eprintln!("skipping: set CORVID_KOTLINC and CORVID_KOTLIN_CLASSPATH to compile the Kotlin SDK");
        return;
    };
    let classpath = classpath.to_string_lossy().into_owned();
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "Models.kt", &emit_sdk(&tensor_contract(), SdkLanguage::Kotlin).unwrap().remove(0).contents);
    write(
        dir.path(),
        "Check.kt",
        &format!(
            r####"import kotlinx.serialization.json.Json

fun refused(text: String, expected: String) {{
    val failure = runCatching {{ Reading.fromJson(text) }}.exceptionOrNull()
    check(failure != null && (failure.message ?: "").contains(expected)) {{ "expected a refusal naming `$expected`, got $failure" }}
}}

fun main() {{
    val reading = Reading.fromJson("""{READING}""")
    check(reading.values.shape == listOf(1L, 2L) && reading.values.data == listOf(1.5, -2.0)) {{ "values: ${{reading.values}}" }}
    check(reading.ids.data == listOf(9007199254740993L) && reading.mask[0].data == listOf(true, false)) {{ "ids: ${{reading.ids}}" }}
    check(Json.parseToJsonElement(reading.toJson()) == Json.parseToJsonElement("""{READING}""")) {{ "round trip: ${{reading.toJson()}}" }}
    refused("""{WRONG_ELEMENT}""", "expected `Float32`")
    refused("""{READING}""".replace("[1, 2], \"data\": [1.5, -2.0]", "[1, 3], \"data\": [1.5, -2.0, 3.0]"), "expected a shape [batch, 2]")
    refused("""{READING}""".replace("[1.5, -2.0]", "[1.5]"), "expected 2 elements")
    refused("""{READING}""".replace("[\"9007199254740993\"]", "[7]"), "an Int64 as decimal text")
    refused("""{READING}""".replace("[\"9007199254740993\"]", "[\"9223372036854775808\"]"), "an Int64 as decimal text")
    val outputs: pair.Outputs = pair.Outputs.fromJson("""{OUTPUTS}""")
    check(outputs.doubled.data == listOf(2.0, 4.0)) {{ "outputs: $outputs" }}
    println("ok")
}}
"####
        ),
    );
    let jar = dir.path().join("check.jar");
    run(
        Command::new(&kotlinc)
            .args(["-cp", &classpath, "-include-runtime", "-d"])
            .arg(&jar)
            .args(["Models.kt", "Check.kt"])
            .current_dir(dir.path()),
        "kotlinc",
    );
    let separator = if cfg!(windows) { ";" } else { ":" };
    let stdout = run(
        Command::new(std::env::var_os("CORVID_JAVA").unwrap_or_else(|| "java".into()))
            .arg("-cp")
            .arg(format!("{}{separator}{classpath}", jar.display()))
            .arg("CheckKt")
            .current_dir(dir.path()),
        "java",
    );
    assert_eq!(stdout.trim(), "ok");
}
