//! The project's recorded answers, placed beside a native binary.
//!
//! A project that says `answers = "recorded"` is answered from its
//! `answers/` folder by `corvid run`, `corvid serve` and `corvid test`. The
//! binary `corvid build` makes reads the `corvid.toml` placed beside it and
//! the `answers/` folder beside that, so the folder travels with it
//! (docs/proposals/a-built-program-follows-its-answers-line.md).

use std::path::{Path, PathBuf};

use corvid_types::config::AnswerSource;

/// Copy the project's `answers/` beside `binary` when the project answers
/// from recordings, replacing an earlier build's copy so an answer the
/// project removed is not served. Returns the folder placed, if any. A
/// project that asks live models places nothing: its carried `corvid.toml`
/// says live, so a stale folder beside the binary is never read.
pub(crate) fn place_answers_beside(source_path: &Path, binary: &Path) -> anyhow::Result<Option<PathBuf>> {
    let Some(beside) = binary.parent() else { return Ok(None) };
    let Some((_, config)) = crate::config_loader::project_config_for(source_path)? else { return Ok(None) };
    if config.models.source().map_err(anyhow::Error::msg)? != AnswerSource::Recorded {
        return Ok(None);
    }
    let from = crate::answers_dir_for(source_path).map_err(anyhow::Error::msg)?;
    let to = beside.join("answers");
    if same_folder(&from, &to) {
        return Ok(Some(to));
    }
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(|error| anyhow::anyhow!("replace `{}`: {error}", to.display()))?;
    }
    std::fs::create_dir_all(&to).map_err(|error| anyhow::anyhow!("create `{}`: {error}", to.display()))?;
    // A project that has recorded nothing yet has no folder; the empty one
    // placed beside the binary refuses each question by name, as the
    // project's own missing folder does under `corvid run`.
    if from.is_dir() {
        copy_folder(&from, &to).map_err(|error| anyhow::anyhow!("place `{}` beside the binary: {error}", from.display()))?;
    }
    Ok(Some(to))
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir_all(&target)?;
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::place_answers_beside;

    #[test]
    fn a_recorded_projects_answers_are_placed_beside_and_replaced_on_the_next_build() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("corvid.toml"), "[models]\nanswers = \"recorded\"\n").unwrap();
        std::fs::create_dir(project.path().join("answers")).unwrap();
        std::fs::write(project.path().join("answers/label.jsonl"), "{\"asked\":\"a\",\"answer\":\"b\"}\n").unwrap();
        let source = project.path().join("main.cor");
        let bin = project.path().join("target/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let binary = bin.join("main");

        let placed = place_answers_beside(&source, &binary).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(placed.join("label.jsonl")).unwrap(), "{\"asked\":\"a\",\"answer\":\"b\"}\n");

        std::fs::remove_file(project.path().join("answers/label.jsonl")).unwrap();
        place_answers_beside(&source, &binary).unwrap();
        assert!(!bin.join("answers/label.jsonl").exists(), "an answer the project removed is not served by the next build");
    }

    #[test]
    fn a_live_project_places_nothing() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("corvid.toml"), "[models]\nanswers = \"live\"\n").unwrap();
        std::fs::create_dir(project.path().join("answers")).unwrap();
        let binary = project.path().join("target/bin/main");
        assert!(place_answers_beside(&project.path().join("main.cor"), &binary).unwrap().is_none());
    }

    #[test]
    fn a_binary_built_into_the_project_folder_keeps_its_answers() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("corvid.toml"), "[models]\nanswers = \"recorded\"\n").unwrap();
        std::fs::create_dir(project.path().join("answers")).unwrap();
        std::fs::write(project.path().join("answers/label.jsonl"), "{}\n").unwrap();
        let binary = project.path().join("main");
        place_answers_beside(&project.path().join("main.cor"), &binary).unwrap();
        assert!(project.path().join("answers/label.jsonl").exists(), "the project's own folder is never deleted");
    }
}
