//! Opening a model file on the backend `corvid.toml` chooses for it
//! (`[models.backends]`, `[models.onnxruntime]`). The driver opens each
//! model a program imports through here when it checks the program, and a
//! native binary or library opens the same models through here when it
//! starts, with the `corvid.toml` beside it (native local models NL-7), so
//! a choice the checker accepted is the choice the program runs with, and a
//! refusal reads the same in both.

use crate::{CorvidConfig, LoadedModel};
use corvid_models::{ExecutionProvider, GgufFile, ModelBackend, ModelError, ModelFile, ModelFormat};
use std::path::Path;
use std::sync::Arc;

/// The model file at `path`, imported as `alias` and named `named` in
/// messages, opened on the backend `config` chooses for `alias`, or on its
/// format's default engine when none is chosen. A backend chosen for a model
/// that runs on its own (a tokenizer, an embedding folder) is refused.
pub fn open_model_on_chosen_backend(path: &Path, named: &str, alias: &str, config: Option<&CorvidConfig>) -> Result<LoadedModel, ModelError> {
    let chosen = config.and_then(|config| config.models.backends.get(alias)).map(String::as_str);
    let opened = match (ModelFormat::of(path), chosen) {
        (Some(ModelFormat::Gguf), Some(chosen)) if chosen != "candle" => GgufFile::open(path, named).and_then(|model| match chosen {
            "llama-cpp" => model.on_llama_cpp().map(|model| LoadedModel::Language(Arc::new(model))),
            other => Err(ModelError::WrongKind {
                path: named.to_string(),
                reason: format!(
                    "`[models.backends] {alias} = \"{other}\"` names no backend for a GGUF model; it runs on `candle` (the default) or `llama-cpp`"
                ),
            }),
        }),
        (None | Some(ModelFormat::Onnx), Some(chosen)) => {
            ModelFile::open(path, named).and_then(|model| on_backend(model, alias, chosen, config).map(|model| LoadedModel::Tensors(Arc::new(model))))
        }
        _ => LoadedModel::open(path, named),
    }?;
    if let Some(chosen) = chosen {
        if !matches!(opened, LoadedModel::Tensors(_) | LoadedModel::Language(_)) {
            return Err(ModelError::WrongKind {
                path: named.to_string(),
                reason: format!(
                    "`[models.backends] {alias} = \"{chosen}\"` chooses an engine for an ONNX or GGUF model; this model runs on its own backend"
                ),
            });
        }
    }
    Ok(opened)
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
