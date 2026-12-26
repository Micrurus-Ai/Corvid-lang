//! The Python functions a program imports, as the runtime calls them.
//!
//! Each `import python` function is lowered to a tool named
//! `python:<module>.<function>`. This module turns each into one spec,
//! derived once from the IR. Both engines install the same specs and reach
//! Python only through `Runtime::call_tool` with that name:
//!
//! - the interpreter installs them when it starts a program;
//! - a native binary embeds their JSON form ([`python_calls_json`]),
//!   reads it back with [`python_calls_from_json`] and installs it with
//!   `RuntimeBuilder::python_calls` before its runtime starts.
//!
//! So the policy check, the call, what a declared return type makes of
//! Python's answer, the secret scrub of an exception's words, replay and
//! the job journal are one path for both engines, not two copies.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::PythonReturns;

/// What every Python call's tool name starts with.
pub const PYTHON_CALL_PREFIX: &str = "python:";

/// Whether `name` is a call to an imported Python function. The lowering
/// gives only such calls this prefix; no name a program writes can hold
/// `:`.
pub fn is_python_call(name: &str) -> bool {
    name.starts_with(PYTHON_CALL_PREFIX)
}

/// One imported Python function, as the runtime calls it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PythonCallSpec {
    /// The module as the source writes it, which is how traces name it.
    pub module: String,
    pub member: String,
    /// The project's own file, for a module written as a path. `None` is
    /// an installed module.
    pub file: Option<ProjectFile>,
    /// The effects the import declares, which the policy check reads.
    pub effects: Vec<String>,
    pub returns: PythonReturns,
}

impl PythonCallSpec {
    /// The tool name calls reach it by: `python:<module>.<member>`.
    pub fn tool_name(&self) -> String {
        format!("{PYTHON_CALL_PREFIX}{}.{}", self.module, self.member)
    }
}

/// A project's own Python file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFile {
    /// Where the file is. The interpreter holds the path the driver found;
    /// a built program's embedded form holds it relative to the folder the
    /// program runs from, and [`python_calls_from_json`] makes it whole.
    pub path: PathBuf,
    /// The file's SHA-256, in lowercase hex, when a build recorded it. The
    /// start check refuses a file whose contents changed since. `None` on
    /// the interpreter, which runs the file as it is now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// The installed specs, keyed by tool name.
pub type PythonCalls = BTreeMap<String, PythonCallSpec>;

/// Every Python call in a lowered file, keyed by tool name. The single
/// projection from IR to spec: the interpreter installs the result, and
/// [`python_calls_json`] is its embedded form.
pub fn python_calls_from_ir(ir: &corvid_ir::IrFile) -> PythonCalls {
    ir.tools
        .iter()
        .filter_map(|tool| {
            let python = tool.python.as_ref()?;
            let spec = PythonCallSpec {
                module: python.module.clone(),
                member: python.member.clone(),
                file: python.file.as_ref().map(|path| ProjectFile { path: path.clone(), sha256: None }),
                effects: tool.effect_names.clone(),
                returns: PythonReturns::for_declared(&tool.return_ty),
            };
            Some((tool.name.clone(), spec))
        })
        .collect()
}

/// The specs [`python_calls_from_ir`] derives, as the JSON a native binary
/// embeds; `None` when the program imports no Python. Each project file is
/// written relative to `project` and carries its checksum, so the binary
/// holds no machine's path and refuses a file changed after the build.
pub fn python_calls_json(ir: &corvid_ir::IrFile, project: &Path) -> Result<Option<String>, String> {
    let mut calls = python_calls_from_ir(ir);
    if calls.is_empty() {
        return Ok(None);
    }
    for spec in calls.values_mut() {
        if let Some(file) = &mut spec.file {
            let contents = std::fs::read(&file.path)
                .map_err(|error| format!("cannot read the Python file `{}`: {error}", file.path.display()))?;
            file.sha256 = Some(sha256_hex(&contents));
            if let Ok(relative) = file.path.strip_prefix(project) {
                file.path = relative.to_path_buf();
            }
        }
    }
    Ok(Some(serde_json::to_string(&calls).expect("Python call specs serialize")))
}

/// Read back [`python_calls_json`]. A project file's relative path is made
/// whole against `beside`, the folder the program's files were placed in.
pub fn python_calls_from_json(text: &str, beside: &Path) -> Result<PythonCalls, String> {
    let mut calls: PythonCalls =
        serde_json::from_str(text).map_err(|e| format!("the embedded Python calls do not read back: {e}"))?;
    for spec in calls.values_mut() {
        if let Some(file) = &mut spec.file {
            if file.path.is_relative() {
                file.path = beside.join(&file.path);
            }
        }
    }
    Ok(calls)
}

/// A file's SHA-256 in lowercase hex, as a build records it and the start
/// check compares it.
pub fn sha256_hex(contents: &[u8]) -> String {
    corvid_hex::encode(&Sha256::digest(contents))
}

/// The start check's step for the project's own files: each is there, and
/// unchanged when a build recorded its checksum. It needs no Python, so a
/// build can test the files it placed against the same rule the program
/// applies when it starts.
pub fn check_project_files<'a>(files: impl IntoIterator<Item = &'a ProjectFile>) -> Result<(), crate::RuntimeError> {
    for file in files {
        let contents = std::fs::read(&file.path).map_err(|error| crate::RuntimeError::PythonUnavailable {
            reason: format!(
                "this program calls Python in `{}`, and that file cannot be read here ({error}). Put it back where the \
                 program imports it from",
                file.path.display()
            ),
        })?;
        if let Some(recorded) = &file.sha256 {
            if sha256_hex(&contents) != *recorded {
                return Err(crate::RuntimeError::PythonUnavailable {
                    reason: format!("`{}` changed after this program was built; build it again", file.path.display()),
                });
            }
        }
    }
    Ok(())
}

/// Checks, before a program does any work, that everything its Python
/// calls need is on this machine: Python, the plugin, each installed
/// module, and each project file with the modules it imports. Stops at
/// the first step that fails, naming what is missing and what to do. A
/// program with no Python calls passes without looking.
///
/// `corvid serve`, `corvid run` and a built program all reach this through
/// `Runtime::check_python_at_start`, which skips it on a replay.
pub fn start_check(calls: &PythonCalls) -> Result<(), crate::RuntimeError> {
    if calls.is_empty() {
        return Ok(());
    }
    #[cfg(feature = "python")]
    {
        crate::python_start_check::start_check(calls.values())
    }
    #[cfg(not(feature = "python"))]
    {
        Err(crate::RuntimeError::PythonUnavailable {
            reason: "this program calls Python, and this runtime was built without Python support".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(file: Option<ProjectFile>) -> PythonCallSpec {
        PythonCallSpec {
            module: "../python/forecast".into(),
            member: "next_week".into(),
            file,
            effects: vec!["pure".into()],
            returns: PythonReturns::ResultWithText,
        }
    }

    #[test]
    fn the_embedded_form_reads_back_with_its_file_beside_the_program() {
        let calls: PythonCalls = [(
            "python:../python/forecast.next_week".to_string(),
            spec(Some(ProjectFile { path: PathBuf::from("python/forecast.py"), sha256: Some("ab".into()) })),
        )]
        .into();
        let text = serde_json::to_string(&calls).unwrap();
        let beside = Path::new("/srv/bakery");
        let read = python_calls_from_json(&text, beside).unwrap();
        let file = read.values().next().unwrap().file.clone().unwrap();
        assert_eq!(file.path, beside.join("python/forecast.py"));
        assert_eq!(file.sha256.as_deref(), Some("ab"));
        assert_eq!(read.values().next().unwrap().returns, PythonReturns::ResultWithText);
    }

    #[test]
    fn a_spec_is_reached_by_the_name_the_lowering_gives_it() {
        assert_eq!(spec(None).tool_name(), "python:../python/forecast.next_week");
        assert!(is_python_call(&spec(None).tool_name()));
        assert!(!is_python_call("charge"));
    }

    #[test]
    fn a_program_without_python_passes_the_start_check_without_looking() {
        assert!(start_check(&PythonCalls::new()).is_ok());
    }

    #[test]
    fn a_checksum_is_lowercase_hex_sha256() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }
}
