//! A contract holding a tensor or a model's outputs record is written by
//! the TypeScript client (review item 15) and refused by the Swift, Kotlin
//! and Python generators before any code is written, naming each place,
//! so no generated client fails to compile.

use corvid_abi::app_contract::{effect_decls_of, emit_application_contract, ApplicationContract, ContractOptions};
use corvid_abi::frontend_gen::emit_react_frontend;
use corvid_abi::sdk_gen::{emit_sdk, SdkLanguage};
use corvid_abi::ts_client::emit_ts_client;
use corvid_types::effects::EffectRegistry;

fn contract(src: &str) -> ApplicationContract {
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
        &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now" },
    )
}

const TENSORS: &str = r#"
public type Reading:
    label: String
    values: Tensor<Float32, [batch, 8]>

public type Counts:
    ids: List<Tensor<Int64, [n]>>

public agent latest(label: String) -> Reading:
    return Reading(label, Tensor.float32([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0], [1, 8]))

public agent ids(n: Int) -> List<Tensor<Int64, [n]>>:
    return []
"#;

#[test]
fn the_sdks_without_tensors_refuse_one_by_name() {
    let contract = contract(TENSORS);
    let refusals: Vec<_> = [SdkLanguage::Swift, SdkLanguage::Kotlin, SdkLanguage::Python]
        .into_iter()
        .map(|language| emit_sdk(&contract, language).unwrap_err())
        .collect();
    let expected = &refusals[0];
    assert!(refusals.iter().all(|refusal| refusal == expected), "one refusal for every such SDK: {refusals:#?}");
    let text = expected.to_string();
    assert!(text.contains("field `values` of `Reading`: `Tensor<Float32, [batch, 8]>` holds a tensor"), "{text}");
    assert!(text.contains("the result of agent `ids`: `List<Tensor<Int64, [n]>>`"), "{text}");
    assert!(text.contains("TypeScript client"), "it says where tensors are written: {text}");
    assert!(!text.contains("label"), "a field every SDK writes is not named: {text}");
}

/// The TypeScript client writes each tensor as its public JSON form, with
/// the element as a literal, every fixed width in a tuple and `Int64` data
/// as exact text, plus one union of every tensor discriminated on
/// `element`.
#[test]
fn the_typescript_client_writes_tensors() {
    let contract = contract(TENSORS);
    for files in [emit_ts_client(&contract).unwrap(), emit_react_frontend(&contract).unwrap(), emit_sdk(&contract, SdkLanguage::TypeScript).unwrap()] {
        assert!(files.iter().any(|file| file.contents.contains("data: number[] }")), "every TypeScript output writes tensors");
    }
    let types = emit_ts_client(&contract).unwrap().into_iter().find(|f| f.filename == "types.ts").unwrap().contents;
    assert!(types.contains(r#"values: { element: "Float32"; shape: [number, 8]; data: number[] };"#), "{types}");
    assert!(types.contains("export type Tensor =\n"), "{types}");
    assert!(types.contains(r#"| { element: "Int64"; shape: number[]; data: string[] }"#), "{types}");
    assert!(types.contains(r#"ids: Array<{ element: "Int64"; shape: [number]; data: string[] }>;"#), "{types}");
}

/// A program with no tensor gets no `Tensor` union.
#[test]
fn a_contract_without_tensors_has_no_tensor_union() {
    let contract = contract("public type Card:\n    title: String\n\npublic agent card(title: String) -> Card:\n    return Card(title)\n");
    let types = emit_ts_client(&contract).unwrap().into_iter().find(|f| f.filename == "types.ts").unwrap().contents;
    assert!(!types.contains("Tensor"), "{types}");
}

#[test]
fn a_contract_without_them_is_written_as_before() {
    let contract = contract("public type Card:\n    title: String\n\npublic agent card(title: String) -> Card:\n    return Card(title)\n");
    assert!(emit_ts_client(&contract).is_ok());
    for language in [SdkLanguage::TypeScript, SdkLanguage::Swift, SdkLanguage::Kotlin, SdkLanguage::Python] {
        assert!(emit_sdk(&contract, language).is_ok());
    }
}
