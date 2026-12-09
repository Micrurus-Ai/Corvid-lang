//! Runs every chain of the provenance benchmark
//! (`benches/moat/provenance_preservation/chains`) on the interpreter,
//! with fixed tool and model answers, and checks that the value each
//! chain returns still carries the retrieval it started from.
//!
//! The published result used to come from reading each chain's return
//! type with a regular expression: nothing was compiled or run, so the
//! number could not go down. This test is where the number comes from
//! now. The benchmark's runner runs it and reads the lines it prints.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime, MockAdapter, Runtime, Value};
use corvid_runtime::ProvenanceKind;
use corvid_types::Type;
use serde_json::{json, Value as Json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const TEXT: &str = "alpha beta gamma delta epsilon";

/// The fixed answer a tool or a prompt of type `ty` gives.
fn fixture(ty: &Type) -> Result<Json, String> {
    match ty {
        Type::Grounded(inner) => fixture(inner),
        Type::List(inner) => Ok(json!([fixture(inner)?])),
        Type::String => Ok(json!(TEXT)),
        Type::Int => Ok(json!(1)),
        Type::Float => Ok(json!(1.5)),
        Type::Bool => Ok(json!(true)),
        Type::Struct(_) => Ok(json!({"name": TEXT, "price": 1.5, "description": TEXT})),
        other => Err(format!("no fixed answer for `{}`", other.display_name())),
    }
}

/// The retrievals `value` carries, by the name of the tool that made them.
fn retrievals(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Grounded(grounded) => {
            found.extend(
                grounded.provenance.walk().filter(|entry| entry.kind == ProvenanceKind::Retrieval).map(|entry| entry.name.clone()),
            );
            retrievals(&grounded.inner.get(), found);
        }
        Value::List(items) => {
            for item in items.iter_cloned() {
                retrievals(&item, found);
            }
        }
        _ => {}
    }
}

/// `preserved` when the chain's last agent returns a value carrying every
/// retrieval tool the chain declares, `lost` when it runs and does not,
/// and `error` with the reason when it does not compile or run.
async fn measure(source_path: &Path) -> (&'static str, String) {
    let run = async {
        let source = std::fs::read_to_string(source_path).map_err(|e| e.to_string())?;
        let ir = compile_to_ir_with_config_at_path(&source, source_path, None)
            .map_err(|diagnostics| format!("compile: {}", diagnostics.iter().map(|d| d.message.as_str()).collect::<Vec<_>>().join("; ")))?;
        let agent = ir.agents.last().ok_or("the chain declares no agent")?;
        let types = ir.types.iter().map(|ty| (ty.id, ty)).collect();
        let mut args = Vec::new();
        for param in &agent.params {
            args.push(corvid_vm::json_to_value(fixture(&param.ty)?, &param.ty, &types).map_err(|e| format!("{e:?}"))?);
        }
        let mut runtime = Runtime::builder();
        let mut expected = BTreeSet::new();
        for tool in &ir.tools {
            if tool.name.starts_with("retrieve") {
                expected.insert(tool.name.clone());
            }
            let answer = fixture(&tool.return_ty)?;
            runtime = runtime.tool(tool.name.clone(), move |_| {
                let answer = answer.clone();
                async move { Ok(answer) }
            });
        }
        if expected.is_empty() {
            return Err("the chain declares no retrieval tool".to_string());
        }
        let mut model = MockAdapter::new("fixture");
        for prompt in &ir.prompts {
            model = model.reply(&prompt.name, fixture(&prompt.return_ty)?);
        }
        let runtime = runtime.llm(Arc::new(model)).default_model("fixture").build();
        let value = run_ir_with_runtime(&ir, Some(&agent.name), args, &runtime).await.map_err(|e| e.user_facing_detail())?;
        let mut found = BTreeSet::new();
        retrievals(&value, &mut found);
        Ok::<_, String>((expected.is_subset(&found), format!("expected {expected:?}, returned {found:?}")))
    };
    match run.await {
        Ok((true, note)) => ("preserved", note),
        Ok((false, note)) => ("lost", note),
        Err(reason) => ("error", reason),
    }
}

fn chains() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benches/moat/provenance_preservation/chains");
    let mut chains: Vec<PathBuf> =
        std::fs::read_dir(&root).expect("the benchmark's chains").map(|entry| entry.unwrap().path()).filter(|path| path.is_dir()).collect();
    chains.sort();
    chains
}

/// Every chain runs and keeps its retrieval. A line of JSON per chain is
/// printed for the benchmark's runner.
#[tokio::test]
async fn every_chain_returns_a_value_that_carries_its_retrieval() {
    let mut not_preserved = Vec::new();
    let chains = chains();
    assert!(chains.len() >= 10, "the benchmark has its chains: {}", chains.len());
    for chain in &chains {
        let id = chain.file_name().unwrap().to_string_lossy().to_string();
        let (verdict, note) = measure(&chain.join("corvid.cor")).await;
        println!("PROVENANCE {}", json!({ "chain": id, "verdict": verdict, "note": note }));
        if verdict != "preserved" {
            not_preserved.push(format!("{id}: {verdict}: {note}"));
        }
    }
    assert!(not_preserved.is_empty(), "{not_preserved:#?}");
}
