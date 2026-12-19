//! Check the examples without opening a model or contacting a provider.
use super::{corvid_fences, Fence};
use corvid_ast::{Decl, ImportSource};
use corvid_models::{Dim, ElementType, ModelSignature, TensorSpec};
use corvid_types::model_table::{ModelDeclaration as Model, ModelTable};
use std::collections::HashMap;

pub(super) fn check_page(fences: &[Fence], failures: &mut Vec<String>) {
    assert!(fences.len() >= 12, "a local model example disappeared");
    let narrator = &fences
        .iter()
        .find(|f| f.body.contains("model narrator:"))
        .expect("speech example")
        .body;
    for fence in fences {
        let source = prepare(&fence.body, narrator);
        if let Err(why) = check(&source) {
            failures.push(format!("local-models.md:{} {why}", fence.start_line));
        }
    }
}

fn tensor(name: &str, shape: Vec<Dim>) -> TensorSpec {
    TensorSpec {
        name: name.into(),
        element: ElementType::Float32,
        shape,
    }
}

fn check(source: &str) -> Result<(), String> {
    use Dim::{Fixed as F, Named};
    // Expand only the two abbreviated pins printed on this page.
    let digest = "9f2c".repeat(16);
    let source = source
        .replace(
            "hash:sha256:\"9f2c…\"",
            &format!("hash:sha256:\"{digest}\""),
        )
        .replace("hash:sha256:\"…\"", &format!("hash:sha256:\"{digest}\""));
    let tokens = corvid_syntax::lex(&source).map_err(|errors| format!("{errors:?}"))?;
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    if !errors.is_empty() {
        return Err(format!("{errors:?}"));
    }
    let resolved = corvid_resolve::resolve(&file);
    if !resolved.errors.is_empty() {
        return Err(format!("{:?}", resolved.errors));
    }

    let scorer = ModelSignature {
        inputs: vec![tensor("features", vec![F(1), F(8)])],
        outputs: vec![tensor("score", vec![F(1)])],
    };
    let detector = |boxes, scores| ModelSignature {
        inputs: vec![tensor("image", vec![F(1), F(3), F(640), F(640)])],
        outputs: vec![
            tensor(boxes, vec![Named("n".into()), F(4)]),
            tensor(scores, vec![Named("n".into())]),
        ],
    };
    let plain = detector("boxes", "scores");
    let renamed = detector("onnx::Gemm_12", "output.1");
    let mut declarations = HashMap::new();
    for decl in &file.decls {
        let Decl::Import(import) = decl else { continue };
        if import.source != ImportSource::Model {
            return Err(format!("unexpected module {}", import.module));
        }
        let name = &import.alias.as_ref().ok_or("model needs a name")?.name;
        let declaration = match import.module.as_str() {
            "models/scorer.onnx" => Model::Tensors {
                signature: scorer.clone(),
                sha256: digest.clone(),
            },
            "models/detector.onnx" => Model::Tensors {
                signature: if import.model_outputs.is_empty() {
                    plain.clone()
                } else {
                    renamed.clone()
                },
                sha256: digest.clone(),
            },
            "models/tokenizer.json" => Model::Tokenizer,
            "models/qwen2.5-0.5b-instruct-q4_k_m.gguf" => Model::Language,
            "models/whisper-base" => Model::Speech,
            "models/all-MiniLM-L6-v2" => Model::Embedder {
                dimension: 384,
                sha256: digest.clone(),
            },
            "models/ms-marco-MiniLM-L-6-v2" => Model::Reranker,
            path => return Err(format!("no declaration for {path}")),
        };
        declarations.insert(name.clone(), declaration);
    }
    let models = ModelTable::from_declarations(declarations);
    let checked = corvid_types::typecheck_with_models(&file, &resolved, None, None, &models);
    if !checked.errors.is_empty() {
        return Err(format!("{:?}", checked.errors));
    }
    corvid_ir::lower(&file, &resolved, &checked);
    Ok(())
}

#[test]
fn the_scorer_checks_its_input_shape() {
    let fences = corvid_fences(include_str!("../../../../docs/reference/local-models.md"));
    let scorer = &fences
        .iter()
        .find(|f| f.body.contains("models/scorer.onnx"))
        .expect("scorer example")
        .body;
    let wrong = scorer.replace("[1, 8]", "[1, 7]");
    let error = check(&wrong).unwrap_err();
    assert!(error.contains("ModelCallMismatch"), "{error}");
}

fn prepare(source: &str, narrator: &str) -> String {
    let indent = source.len() - source.trim_start().len();
    let mut body = source
        .lines()
        .map(|line| line.strip_prefix(&source[..indent]).unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let mut context = String::new();
    if body.contains("effects: local_inference") && !body.contains("effect local_inference:") {
        context.push_str("effect local_inference:\n    latency_ms: 40\n\n");
    }
    if body.starts_with("effect transcription_call:") {
        context.push_str("type VoiceNote:\n    audio: Upload<Audio>\n\n");
    }
    if body.starts_with("route ") {
        context.push_str(narrator);
        context.push_str("\n\ntype Note:\n    text: String\n\nidentity users:\n    provider google\n    provisioning:\n        first_login: invited\n        tenant: fixed(\"notes\")\n\ntraces: none\n\nserver notes:\n");
        body = body.lines().map(|line| format!("    {line}\n")).collect();
    }
    if body.contains("table Passage:") || body.contains("Chunk.nearest") {
        context.push_str("database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\n");
    }
    if body.contains("Chunk.nearest") {
        context.push_str("import model \"models/all-MiniLM-L6-v2\" as text_small effects: local_inference\n\ntable Chunk grounded:\n    key id: String\n    text: String\n    meaning: Embedding<text_small>\n\n");
    }
    format!("{context}{body}\n")
}
