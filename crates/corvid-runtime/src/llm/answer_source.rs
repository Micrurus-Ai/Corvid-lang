//! Where a run's model answers come from: the one decision `corvid run`,
//! `corvid serve`, `corvid test` and a built program all make here.
//!
//! A project declares it in `corvid.toml` (`[models] answers = "recorded"`).
//! The person starting a run may choose instead, by name, with
//! `CORVID_ANSWERS`. A built program reads the `corvid.toml` that `corvid
//! build` placed beside it (or the file `CORVID_CONFIG` names), and its
//! recordings from the `answers/` folder beside that file, so it answers as
//! its project said wherever it is started. A built library reads only the
//! file `CORVID_CONFIG` names
//! (docs/proposals/a-built-program-follows-its-answers-line.md).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use corvid_types::config::{AnswerSource, ModelsConfig};

use super::recorded::RecordedAnswers;

/// The variable that chooses the answer source by name, over the project's
/// line: `recorded` or `live`.
pub const ANSWERS_ENV: &str = "CORVID_ANSWERS";

/// The answers a run uses, given its project's `[models]` and the folder
/// its recordings are in: `None` when it asks live models. `CORVID_ANSWERS`
/// wins over the project's line. A line that names no source Corvid knows,
/// or a model for unrecorded questions in a project that is not recorded,
/// is refused, never read as live.
pub fn recorded_answers_for(declared: ModelsConfig, answers_dir: PathBuf) -> Result<Option<Arc<RecordedAnswers>>, String> {
    let declared = match std::env::var(ANSWERS_ENV) {
        Ok(chosen) => ModelsConfig { answers: Some(chosen), ..Default::default() },
        Err(_) => declared,
    };
    // Checked before the source: a model named for unrecorded questions in
    // a project that does not answer from recordings is a mistake to say,
    // not a line to ignore.
    let unrecorded = declared.unrecorded_model()?.map(str::to_string);
    if declared.source()? != AnswerSource::Recorded {
        return Ok(None);
    }
    Ok(Some(Arc::new(RecordedAnswers::for_project(answers_dir, unrecorded.as_deref()))))
}

/// The answers a built program uses.
///
/// - `CORVID_RECORDED_ANSWERS_DIR` names the folder, as `corvid run` and an
///   operator set it: the program answers from it, unless `CORVID_ANSWERS`
///   says `live`.
/// - Otherwise the program follows the configuration it carries: the file
///   `CORVID_CONFIG` names, or the `corvid.toml` beside the executable, with
///   the recordings in the `answers/` folder beside that file.
pub fn recorded_answers_for_built_program() -> Result<Option<Arc<RecordedAnswers>>, String> {
    recorded_answers_carried_in(carried_config())
}

/// The answers a built library uses. A library reads only the
/// configuration its host names with `CORVID_CONFIG` (config location
/// CL-1), so it follows that file's `answers` line, with the recordings in
/// the `answers/` beside it. `CORVID_RECORDED_ANSWERS_DIR` and
/// `CORVID_ANSWERS` choose by name, as for a built program.
pub fn recorded_answers_for_library() -> Result<Option<Arc<RecordedAnswers>>, String> {
    recorded_answers_carried_in(named_config())
}

/// The answers of a build whose configuration is `config`, if it has one.
fn recorded_answers_carried_in(config: Option<PathBuf>) -> Result<Option<Arc<RecordedAnswers>>, String> {
    if let Some(dir) = std::env::var_os(super::providers::RECORDED_ANSWERS_DIR_ENV) {
        if std::env::var(ANSWERS_ENV).ok().as_deref() == Some("live") {
            return Ok(None);
        }
        let unrecorded = std::env::var(super::providers::UNRECORDED_MODEL_ENV).ok();
        return Ok(Some(Arc::new(RecordedAnswers::for_project(PathBuf::from(dir), unrecorded.as_deref()))));
    }
    let Some(config) = config else {
        return recorded_answers_for(ModelsConfig::default(), PathBuf::from("answers"));
    };
    let declared = if config.is_file() {
        corvid_types::CorvidConfig::load_from_path(&config)
            .map_err(|error| format!("`{}` cannot be read: {error}", config.display()))?
            .map(|config| config.models)
            .unwrap_or_default()
    } else {
        ModelsConfig::default()
    };
    recorded_answers_for(declared, answers_beside(&config))
}

/// The configuration a built program carries: the file `CORVID_CONFIG`
/// names, or the `corvid.toml` beside the executable, as the model catalog
/// reads it (config location CL-1).
pub(crate) fn carried_config() -> Option<PathBuf> {
    if let Some(named) = named_config() {
        return Some(named);
    }
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("corvid.toml"))
}

/// The file `CORVID_CONFIG` names, if it names one.
pub(crate) fn named_config() -> Option<PathBuf> {
    std::env::var_os("CORVID_CONFIG").filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// The recordings that belong with a configuration file: the `answers/`
/// folder beside it, as a project keeps them beside its `corvid.toml`.
pub fn answers_beside(config: &Path) -> PathBuf {
    config.parent().unwrap_or_else(|| Path::new(".")).join("answers")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn models(answers: Option<&str>, unrecorded: Option<&str>) -> ModelsConfig {
        ModelsConfig { answers: answers.map(str::to_string), unrecorded: unrecorded.map(str::to_string), ..Default::default() }
    }

    #[test]
    fn a_recorded_project_answers_from_its_folder_and_a_live_one_asks_a_model() {
        // `CORVID_ANSWERS` is read here; the test process does not set it.
        if std::env::var_os(ANSWERS_ENV).is_some() {
            return;
        }
        let recorded = recorded_answers_for(models(Some("recorded"), None), PathBuf::from("/p/answers")).unwrap();
        assert!(recorded.is_some());
        assert!(recorded_answers_for(models(Some("live"), None), PathBuf::from("/p/answers")).unwrap().is_none());
        assert!(recorded_answers_for(models(None, None), PathBuf::from("/p/answers")).unwrap().is_none());
        assert!(recorded_answers_for(models(Some("sometimes"), None), PathBuf::from("/p/answers")).is_err());
        assert!(recorded_answers_for(models(Some("live"), Some("ollama:llama3.2")), PathBuf::from("/p/answers")).is_err());
    }

    #[test]
    fn the_recordings_are_the_folder_beside_the_configuration() {
        assert_eq!(answers_beside(Path::new("/srv/app/corvid.toml")), PathBuf::from("/srv/app/answers"));
        assert_eq!(answers_beside(Path::new("corvid.toml")), PathBuf::from("answers"));
    }
}
