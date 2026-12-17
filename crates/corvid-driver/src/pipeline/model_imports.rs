//! Opening the model files a program imports (B51), before it is checked,
//! so a call is typed against the signature its file declares. A model is
//! read relative to the file that imports it. A missing file, a file that
//! is not a model, or a model whose backend this corvid was not built with
//! is a diagnostic at the import, and a changed file a pinned import names
//! is refused. Importing a model publishes nothing: only a declared action
//! or route exposes anything, under its own policy.

use crate::diagnostic::Diagnostic;
use corvid_ast::{Decl, File, ImportSource};
use corvid_models::ModelError;
use corvid_types::{CorvidConfig, ModelTable};
use std::path::Path;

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
        // A model file is read from beside the program's file, never from
        // whatever folder the compiler happens to run in.
        if source_path == crate::modules::no_file() {
            diagnostics.push(Diagnostic {
                origin: None,
                span: import.span,
                message: format!(
                    "the model file `{}` is found from the folder of the program's file, and this source was compiled with no file",
                    import.module
                ),
                hint: Some("compile the program from its file, as `corvid check app.cor` does".to_string()),
                code: "E0339",
            });
            continue;
        }
        let path = base.join(&import.module);
        let refuse = |error: ModelError| Diagnostic {
            origin: None,
            span: import.span,
            hint: matches!(error, ModelError::BackendNotBuilt { .. })
                .then(|| "a release of corvid runs local models; see the install instructions".to_string()),
            message: error.to_string(),
            code: "E0339",
        };
        // The one opener a native program's startup uses too, with the
        // backend `corvid.toml` chooses (native local models NL-7).
        let opened = corvid_types::open_model_on_chosen_backend(&path, &import.module, &alias.name, config);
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
