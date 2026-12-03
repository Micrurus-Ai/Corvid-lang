//! Placing a native program's models beside its binary (native local models
//! NL-2b).
//!
//! A native binary opens each model it imports at its path from the source,
//! resolved against the directory that holds the binary, so the binary and
//! its `models/` folder are one bundle that runs from any working
//! directory. `corvid build` and a native `corvid run` place each file
//! there: as a hard link when the binary is on the same file system, so
//! large weights are not copied, and as a copy otherwise. Each placed file
//! is checked against the SHA-256 the program was compiled against; the
//! binary checks it again when it starts.
//! (`docs/proposals/native-local-models.md`)

use std::path::{Path, PathBuf};

/// Place each model the program's own file imports beside `binary`, at its
/// path from `source_path`; the placed paths. Native code calls no other
/// model (`native_ability`).
pub(crate) fn place_models_beside(source_path: &Path, ir: &corvid_ir::IrFile, binary: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let Some(beside) = binary.parent() else { return Ok(Vec::new()) };
    let source_dir = source_path.parent().unwrap_or_else(|| Path::new("."));
    let mut placed = Vec::new();
    for import in ir.imports.iter().filter(|import| import.declared_in.is_none()) {
        // The model kinds native code calls: tensor models and tokenizers.
        let Some(model @ (corvid_models::LoadedModel::Tensors(_) | corvid_models::LoadedModel::Tokenizer(_))) = &import.model else { continue };
        let wanted = &model.identity().sha256;
        let from = source_dir.join(&import.module);
        let to = beside.join(&import.module);
        if from == to {
            placed.push(to);
            continue;
        }
        if sha256_of(&to).as_deref() != Some(wanted.as_str()) {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|error| anyhow::anyhow!("create `{}` for the model `{}`: {error}", parent.display(), import.module))?;
            }
            if to.exists() {
                std::fs::remove_file(&to).map_err(|error| anyhow::anyhow!("replace `{}`: {error}", to.display()))?;
            }
            if std::fs::hard_link(&from, &to).is_err() {
                std::fs::copy(&from, &to).map_err(|error| anyhow::anyhow!("place the model `{}` beside the binary: {error}", from.display()))?;
            }
            if sha256_of(&to).as_deref() != Some(wanted.as_str()) {
                anyhow::bail!(
                    "the model `{}` changed after the program was checked: `{}` is not the file it was compiled against; build again",
                    import.module,
                    from.display()
                );
            }
        }
        placed.push(to);
    }
    Ok(placed)
}

fn sha256_of(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| corvid_models::sha256_hex(&bytes))
}
