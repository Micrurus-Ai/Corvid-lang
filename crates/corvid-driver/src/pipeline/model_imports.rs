//! Opening the model files a program imports (B51), before it is checked,
//! so a call is typed against the signature its file declares. A model is
//! read relative to the file that imports it. A missing file, a file that
//! is not a model, or a model whose backend this corvid was not built with
//! is a diagnostic at the import, and a changed file a pinned import names
//! is refused. Importing a model publishes nothing: only a declared action
//! or route exposes anything, under its own policy.

use crate::diagnostic::Diagnostic;
use corvid_ast::{Decl, File, ImportSource};
use corvid_models::{ExecutionProvider, GgufFile, ModelBackend, ModelError, ModelFile, ModelFormat, TokenizerFile, WhisperModel};
use corvid_types::{CorvidConfig, LoadedModel, ModelTable};
use std::path::Path;
use std::sync::Arc;

pub(crate) fn has_model_imports(file: &File) -> bool {
    file.decls.iter().any(|decl| matches!(decl, Decl::Import(import) if import.source == ImportSource::Model))
}

/// The program's model files, by the name it imports each under, and a
/// diagnostic for each one that could not be opened as written.
pub(crate) fn load_model_imports(file: &File, source_path: &Path, config: Option<&CorvidConfig>) -> (ModelTable, Vec<Diagnostic>) {
    let mut table = ModelTable::default();
    let mut diagnostics = Vec::new();
    let base = source_path.parent().unwrap_or_else(|| Path::new("."));
    let models = config.map(|config| &config.models);
    let backends = models.map(|models| &models.backends);
    for decl in &file.decls {
        let Decl::Import(import) = decl else { continue };
        if import.source != ImportSource::Model {
            continue;
        }
        let Some(alias) = import.alias.as_ref() else { continue };
        let path = base.join(&import.module);
        let refuse = |error: ModelError| Diagnostic {
            origin: None,
            span: import.span,
            hint: matches!(error, ModelError::BackendNotBuilt { .. })
                .then(|| "a release of corvid runs local models; see the install instructions".to_string()),
            message: error.to_string(),
            code: "E0339",
        };
        let opened = match ModelFormat::of(&path) {
            Some(ModelFormat::Tokenizer) => {
                TokenizerFile::open(&path, &import.module).map(|tokenizer| LoadedModel::Tokenizer(Arc::new(tokenizer)))
            }
            Some(ModelFormat::Gguf) => GgufFile::open(&path, &import.module).and_then(|model| {
                match backends.and_then(|backends| backends.get(&alias.name)).map(String::as_str) {
                    None | Some("candle") => Ok(LoadedModel::Language(Arc::new(model))),
                    Some("llama-cpp") => model.on_llama_cpp().map(|model| LoadedModel::Language(Arc::new(model))),
                    Some(other) => Err(ModelError::WrongKind {
                        path: import.module.clone(),
                        reason: format!(
                            "`[models.backends] {} = \"{other}\"` names no backend for a GGUF model; it runs on `candle` (the default) or `llama-cpp`",
                            alias.name
                        ),
                    }),
                }
            }),
            Some(ModelFormat::Whisper) => {
                WhisperModel::open(&path, &import.module).map(|model| LoadedModel::Speech(Arc::new(model)))
            }
            Some(ModelFormat::SentenceEncoder) => {
                corvid_models::SentenceEncoder::open(&path, &import.module).map(|model| LoadedModel::Embedder(Arc::new(model)))
            }
            Some(ModelFormat::Reranker) => {
                corvid_models::RerankerModel::open(&path, &import.module).map(|model| LoadedModel::Reranker(Arc::new(model)))
            }
            _ => ModelFile::open(&path, &import.module).and_then(|model| {
                match backends.and_then(|backends| backends.get(&alias.name)) {
                    None => Ok(LoadedModel::Tensors(Arc::new(model))),
                    Some(chosen) => on_backend(model, &alias.name, chosen, config).map(|model| LoadedModel::Tensors(Arc::new(model))),
                }
            }),
        };
        let loaded = match opened {
            Ok(loaded) => loaded,
            Err(error) => {
                diagnostics.push(refuse(error));
                continue;
            }
        };
        let identity = loaded.identity().clone();
        if let Some(pin) = &import.content_hash {
            if !pin.hex.eq_ignore_ascii_case(&identity.sha256) {
                diagnostics.push(Diagnostic {
                    origin: None,
                    span: pin.span,
                    message: format!(
                        "the model `{}` has changed: its SHA-256 is {}, but the import pins {}",
                        import.module, identity.sha256, pin.hex
                    ),
                    hint: Some("if the new file is the one you mean, update the import's `hash:sha256:` pin".to_string()),
                    code: "E0340",
                });
                continue;
            }
        }
        if !matches!(loaded, LoadedModel::Tensors(_) | LoadedModel::Language(_)) {
            if let Some(chosen) = backends.and_then(|backends| backends.get(&alias.name)) {
                diagnostics.push(refuse(ModelError::WrongKind {
                    path: import.module.clone(),
                    reason: format!(
                        "`[models.backends] {} = \"{chosen}\"` chooses an engine for an ONNX or GGUF model; this model runs on its own backend",
                        alias.name
                    ),
                }));
                continue;
            }
        }
        table.models.insert(alias.name.clone(), loaded);
    }
    // An entry must name a model the program imports, so a typo never
    // leaves a model on a backend its author did not choose.
    if let Some(backends) = backends {
        let imported: Vec<&str> = file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Import(import) if import.source == ImportSource::Model => import.alias.as_ref().map(|a| a.name.as_str()),
                _ => None,
            })
            .collect();
        for name in backends.keys().filter(|name| !imported.contains(&name.as_str())) {
            diagnostics.push(Diagnostic {
                origin: None,
                span: corvid_ast::Span::new(0, 0),
                message: format!(
                    "`corvid.toml` chooses a backend for `{name}` under `[models.backends]`, but the program imports no model by that name; it imports {}",
                    if imported.is_empty() { "none".to_string() } else { imported.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ") }
                ),
                hint: Some("name the model as the program imports it (`import model \"…\" as <name>`)".to_string()),
                code: "E0339",
            });
        }
    }
    (table, diagnostics)
}

/// The model on the backend `corvid.toml` names for it: a name Corvid knows,
/// and for ONNX Runtime a library that exists, absolute or relative to the
/// directory of `corvid.toml`, as its other paths are.
fn on_backend(model: ModelFile, name: &str, chosen: &str, config: Option<&CorvidConfig>) -> Result<ModelFile, ModelError> {
    let models = config.map(|config| &config.models);
    let wrong = |reason: String| ModelError::WrongKind { path: model.identity().path.clone(), reason };
    match ModelBackend::named(chosen) {
        Some(ModelBackend::Builtin) => Ok(model),
        Some(ModelBackend::OnnxRuntime) => {
            let Some(library) = models.and_then(|models| models.onnxruntime.library.as_ref()) else {
                return Err(wrong(format!(
                    "`[models.backends] {name} = \"onnxruntime\"` needs the library to load: set `[models.onnxruntime] library` to `libonnxruntime.dylib`, `.so` or `onnxruntime.dll`"
                )));
            };
            let library = match config.and_then(|config| config.source.as_deref()).and_then(Path::parent) {
                Some(dir) => dir.join(library),
                None => library.clone(),
            };
            if !library.is_file() {
                return Err(wrong(format!("the ONNX Runtime library `{}` that `corvid.toml` names does not exist", library.display())));
            }
            let mut providers = Vec::new();
            for named in models.and_then(|models| models.onnxruntime.providers.as_ref()).into_iter().flatten() {
                let provider = ExecutionProvider::named(named).ok_or_else(|| {
                    wrong(format!(
                        "`[models.onnxruntime] providers` names `{named}`, which is not an execution provider Corvid runs; it runs {}",
                        ExecutionProvider::ALL.iter().map(|p| format!("`{}`", p.name())).collect::<Vec<_>>().join(", ")
                    ))
                })?;
                if providers.contains(&provider) {
                    return Err(wrong(format!("`[models.onnxruntime] providers` names `{named}` twice")));
                }
                providers.push(provider);
            }
            if models.and_then(|models| models.onnxruntime.providers.as_ref()).is_some_and(Vec::is_empty) {
                return Err(wrong("`[models.onnxruntime] providers` is empty; name at least `cpu`".to_string()));
            }
            model.on_onnx_runtime(&library, &providers)
        }
        None => Err(wrong(format!(
            "`[models.backends] {name} = \"{chosen}\"` names no backend for an ONNX model; it runs on `tract` (the default) or `onnxruntime`"
        ))),
    }
}
