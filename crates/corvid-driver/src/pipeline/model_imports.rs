//! Opening the model files a program imports (B51), before it is checked,
//! so a call is typed against the signature its file declares. A model is
//! read relative to the file that imports it. A missing file, a file that
//! is not a model, or a model whose backend this corvid was not built with
//! is a diagnostic at the import, and a changed file a pinned import names
//! is refused. Importing a model publishes nothing: only a declared action
//! or route exposes anything, under its own policy.

use crate::diagnostic::Diagnostic;
use corvid_ast::{Decl, File, ImportSource};
use corvid_models::{GgufFile, ModelError, ModelFile, ModelFormat, TokenizerFile, WhisperModel};
use corvid_types::{LoadedModel, ModelTable};
use std::path::Path;
use std::sync::Arc;

pub(crate) fn has_model_imports(file: &File) -> bool {
    file.decls.iter().any(|decl| matches!(decl, Decl::Import(import) if import.source == ImportSource::Model))
}

/// The program's model files, by the name it imports each under, and a
/// diagnostic for each one that could not be opened as written.
pub(crate) fn load_model_imports(file: &File, source_path: &Path) -> (ModelTable, Vec<Diagnostic>) {
    let mut table = ModelTable::default();
    let mut diagnostics = Vec::new();
    let base = source_path.parent().unwrap_or_else(|| Path::new("."));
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
            Some(ModelFormat::Gguf) => GgufFile::open(&path, &import.module).map(|model| LoadedModel::Language(Arc::new(model))),
            Some(ModelFormat::Whisper) => {
                WhisperModel::open(&path, &import.module).map(|model| LoadedModel::Speech(Arc::new(model)))
            }
            _ => ModelFile::open(&path, &import.module).map(|model| LoadedModel::Tensors(Arc::new(model))),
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
        table.models.insert(alias.name.clone(), loaded);
    }
    (table, diagnostics)
}
