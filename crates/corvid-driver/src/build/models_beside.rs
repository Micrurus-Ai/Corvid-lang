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
        // The model kinds native code calls: tensor models, tokenizers and
        // local embedding models.
        let Some(model @ (corvid_models::LoadedModel::Tensors(_) | corvid_models::LoadedModel::Tokenizer(_) | corvid_models::LoadedModel::Embedder(_) | corvid_models::LoadedModel::Language(_))) = &import.model else { continue };
        let wanted = &model.identity().sha256;
        let from = source_dir.join(&import.module);
        let to = beside.join(&import.module);
        if from == to {
            placed.push(to);
            continue;
        }
        if !identical(&to, &import.module, wanted) {
            if to.is_dir() {
                std::fs::remove_dir_all(&to).map_err(|error| anyhow::anyhow!("replace `{}`: {error}", to.display()))?;
            } else if to.exists() {
                std::fs::remove_file(&to).map_err(|error| anyhow::anyhow!("replace `{}`: {error}", to.display()))?;
            }
            place(&from, &to).map_err(|error| anyhow::anyhow!("place the model `{}` beside the binary: {error}", from.display()))?;
            if !identical(&to, &import.module, wanted) {
                anyhow::bail!(
                    "the model `{}` changed after the program was checked: `{}` is not what it was compiled against; build again",
                    import.module,
                    from.display()
                );
            }
        }
        placed.push(to);
    }
    Ok(placed)
}

/// Whether `path` already holds the model compiled against: its identity,
/// read by the opener a native program uses, is `wanted`. A model folder
/// (an embedding model) has an identity of its whole contents.
fn identical(path: &Path, named: &str, wanted: &str) -> bool {
    path.exists() && corvid_models::LoadedModel::open(path, named).is_ok_and(|model| model.identity().sha256 == wanted)
}

/// Place `from` at `to`: a file as a hard link, or a copy when that fails;
/// a folder by placing each file within it the same way.
fn place(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            place(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::hard_link(from, to).or_else(|_| std::fs::copy(from, to).map(|_| ()))
}
