//! A contract holding a type no SDK can write yet, a tensor or a model's
//! outputs record, is refused by every generator before any code is
//! written, naming each place, so no generated client fails to compile.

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

public agent latest(label: String) -> Reading:
    return Reading(label, Tensor.float32([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0], [1, 8]))

public agent ids(n: Int) -> List<Tensor<Int64, [n]>>:
    return []
"#;

#[test]
fn every_generator_refuses_a_tensor_by_name() {
    let contract = contract(TENSORS);
    let mut refusals = vec![emit_ts_client(&contract).unwrap_err(), emit_react_frontend(&contract).unwrap_err()];
    for language in [SdkLanguage::TypeScript, SdkLanguage::Swift, SdkLanguage::Kotlin, SdkLanguage::Python] {
        refusals.push(emit_sdk(&contract, language).unwrap_err());
    }
    let expected = &refusals[0];
    assert!(refusals.iter().all(|refusal| refusal == expected), "one refusal for every SDK: {refusals:#?}");
    let text = expected.to_string();
    assert!(text.contains("field `values` of `Reading`: `Tensor<Float32, [batch, 8]>` holds a tensor"), "{text}");
    assert!(text.contains("the result of agent `ids`: `List<Tensor<Int64, [n]>>`"), "{text}");
    assert!(!text.contains("label"), "a field every SDK writes is not named: {text}");
}

#[test]
fn a_contract_without_them_is_written_as_before() {
    let contract = contract("public type Card:\n    title: String\n\npublic agent card(title: String) -> Card:\n    return Card(title)\n");
    assert!(emit_ts_client(&contract).is_ok());
    for language in [SdkLanguage::TypeScript, SdkLanguage::Swift, SdkLanguage::Kotlin, SdkLanguage::Python] {
        assert!(emit_sdk(&contract, language).is_ok());
    }
}
