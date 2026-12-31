//! Multi-language SDK model generation from the Application Contract
//! (slice 51o).
//!
//! Python and TypeScript include HTTP clients. All targets derive
//! their models from the same application contract.

use crate::app_contract::ApplicationContract;
use crate::ts_client::GeneratedFile;

mod type_name;

mod unwritable;
pub use unwritable::{mentions_tensor, SdkRefusal};
pub(crate) use type_name::TypeName;

mod swift;
use swift::emit_swift;

mod kotlin;
use kotlin::emit_kotlin;

mod python;
mod python_client;
use python::emit_python;

/// A target SDK language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SdkLanguage {
    TypeScript,
    Swift,
    Kotlin,
    Python,
}

impl SdkLanguage {
    pub fn parse(name: &str) -> Option<SdkLanguage> {
        Some(match name.to_ascii_lowercase().as_str() {
            "ts" | "typescript" => SdkLanguage::TypeScript,
            "swift" => SdkLanguage::Swift,
            "kotlin" | "kt" => SdkLanguage::Kotlin,
            "python" | "py" => SdkLanguage::Python,
            _ => return None,
        })
    }

    pub fn slug(&self) -> &'static str {
        match self {
            SdkLanguage::TypeScript => "typescript",
            SdkLanguage::Swift => "swift",
            SdkLanguage::Kotlin => "kotlin",
            SdkLanguage::Python => "python",
        }
    }
}

/// Generate the SDK files for a contract in the chosen language, or
/// refuse, naming each type no SDK writes yet.
pub fn emit_sdk(contract: &ApplicationContract, lang: SdkLanguage) -> Result<Vec<GeneratedFile>, SdkRefusal> {
    if lang == SdkLanguage::TypeScript {
        return crate::ts_client::emit_ts_client(contract);
    }
    Ok(match lang {
        SdkLanguage::TypeScript => unreachable!("returned above"),
        SdkLanguage::Swift => vec![GeneratedFile {
            filename: "Models.swift".to_string(),
            contents: emit_swift(contract),
        }],
        SdkLanguage::Kotlin => vec![GeneratedFile {
            filename: "Models.kt".to_string(),
            contents: emit_kotlin(contract),
        }],
        SdkLanguage::Python => vec![GeneratedFile {
            filename: "models.py".to_string(),
            contents: emit_python(contract) + &python_client::emit(contract)?,
        }],
    })
}

const NOTE_SCAFFOLD: &str =
    "Generated from the Corvid Application Contract. The typed models track the\ncontract exactly; the transport is a scaffold extended as demand proves.";

// ----------------------------- shared -----------------------------

fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_ascii_lowercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app_contract::{effect_decls_of, emit_application_contract, ContractOptions};
    use corvid_types::effects::EffectRegistry;

    pub(crate) fn contract_for(src: &str) -> ApplicationContract {
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        assert!(resolved.errors.is_empty(), "resolve: {:?}", resolved.errors);
        let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
        emit_application_contract(
            &file,
            &resolved,
            &checked,
            &registry,
            &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None },
        )
    }

    /// Actions that take a retry key and actions that do not: one that
    /// needs no sign-in, and one that answers a stream.
    pub(crate) const RETRIED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

action move_card(card: Int) -> String requires authenticated:
    return "moved"

action dial(call: String, retry_key: String) -> Result<Int, String> requires authenticated:
    return Err("busy")

action ping() -> String requires anyone:
    return "pong"

action count(from: Int) -> Stream<Int> requires authenticated:
    yield from

traces: none

server app:
    retries answered for: 24 hours
"#;

    pub(crate) const SRC: &str = "public type Answer:
    text: String
    score: Int

public type RefundError:
    | PaymentNotFound
    | ApprovalDenied(reason: String)

public agent classify(q: String) -> Answer:
    return Answer(q, 1)
";

    #[test]
    fn language_parses_are_case_insensitive() {
        assert_eq!(SdkLanguage::parse("TS"), Some(SdkLanguage::TypeScript));
        assert_eq!(SdkLanguage::parse("Swift"), Some(SdkLanguage::Swift));
        assert_eq!(SdkLanguage::parse("kt"), Some(SdkLanguage::Kotlin));
        assert_eq!(SdkLanguage::parse("py"), Some(SdkLanguage::Python));
        assert_eq!(SdkLanguage::parse("cobol"), None);
    }

    /// B01: every published surface carries a field's JSON key, from the
    /// one rule lowering uses, while the generated code keeps the field
    /// name where the language allows it.
    #[test]
    fn every_surface_uses_the_json_key() {
        let c = contract_for(
            "@json(case: camel)
public type Order:
    order_id: Int
    @json(key: \"created-at\")
    created_at: String

public agent latest(n: Int) -> Order:
    return Order(n, \"today\")
",
        );
        let order = c.types.iter().find(|t| t.name == "Order").expect("Order is published");
        assert_eq!(order.fields[0].key(), "orderId");
        assert_eq!(order.fields[1].key(), "created-at");
        assert_eq!(order.fields[0].name, "order_id");

        let spec = crate::openapi::emit_openapi(&c);
        let schema = &spec["components"]["schemas"]["Order"];
        assert_eq!(schema["required"], serde_json::json!(["orderId", "created-at"]));
        assert_eq!(schema["properties"]["orderId"]["x-corvid-field"], "order_id");

        let ts = emit_sdk(&c, SdkLanguage::TypeScript).unwrap().into_iter().find(|f| f.filename == "types.ts").unwrap().contents;
        assert!(ts.contains("  orderId: number;") && ts.contains("  \"created-at\": string;"), "{ts}");

        let swift = &emit_sdk(&c, SdkLanguage::Swift).unwrap()[0].contents;
        assert!(swift.contains("public var order_id: Int") && swift.contains("case order_id = \"orderId\""), "{swift}");
        let kotlin = &emit_sdk(&c, SdkLanguage::Kotlin).unwrap()[0].contents;
        assert!(kotlin.contains("put(\"orderId\"") && kotlin.contains("obj[\"created-at\"]"), "{kotlin}");
        let python = &emit_sdk(&c, SdkLanguage::Python).unwrap()[0].contents;
        assert!(python.contains("(\"order_id\", \"orderId\", ") && python.contains("    order_id: int"), "{python}");
    }

    /// A variant payload field's refinement reaches the contract as its
    /// bounds, as a record field's does.
    #[test]
    fn a_variant_payload_refinement_reaches_the_contract() {
        let c = contract_for(
            "public type BoardError:
    | ColumnFull(limit: Int where between(1, 50))

public agent full() -> BoardError:
    return ColumnFull(5)
",
        );
        let error = c.types.iter().find(|t| t.name == "BoardError").expect("published");
        let limit = &error.variants[0].fields[0];
        assert_eq!((limit.bounds.minimum, limit.bounds.maximum), (Some(1), Some(50)));
    }

    #[test]
    fn emit_sdk_dispatches_by_language() {
        let c = contract_for(SRC);
        assert_eq!(emit_sdk(&c, SdkLanguage::Swift).unwrap()[0].filename, "Models.swift");
        assert_eq!(emit_sdk(&c, SdkLanguage::Kotlin).unwrap()[0].filename, "Models.kt");
        assert_eq!(emit_sdk(&c, SdkLanguage::Python).unwrap()[0].filename, "models.py");
        // TypeScript reuses the 51l generator (types.ts + api.ts).
        let ts = emit_sdk(&c, SdkLanguage::TypeScript).unwrap();
        assert!(ts.iter().any(|f| f.filename == "types.ts"));
        assert!(ts.iter().any(|f| f.filename == "api.ts"));
    }
}
