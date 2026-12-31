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

/// The name of a call whose usual name, `name`, another declaration that is
/// not the same call has too: `name` with the import that declares it, and
/// the file that import is in.
pub fn name_told_apart(name: &str, alias: &str, file: Option<&str>) -> String {
    match file {
        Some(file) => format!("{name} as {alias} in {file}"),
        None => format!("{name} as {alias}"),
    }
}

/// The usual name of a call [`name_told_apart`] named, or `None` for a call
/// that has only that one.
pub(crate) fn usual_name(name: &str) -> Option<&str> {
    is_python_call(name).then(|| name.split_once(" as "))?.map(|(usual, _)| usual)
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
    /// For each parameter whose type can hold a `Decimal`, its type and
    /// the declarations it reaches, as [`corvid_public_json::DecodePlan`]
    /// writes them; `None` for any other. Empty when none can. Python is
    /// given a `decimal.Decimal` at each place one is
    /// ([`PythonCallSpec::exact_places`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exact: Vec<Option<String>>,
}

impl PythonCallSpec {
    /// Where `args`, the call's arguments as public JSON, hold a
    /// `Decimal`, as JSON pointers into the list of arguments.
    pub fn exact_places(&self, args: &[serde_json::Value]) -> Result<Vec<String>, String> {
        let mut places = Vec::new();
        for (index, (plan, arg)) in self.exact.iter().zip(args).enumerate() {
            if let Some(plan) = plan {
                let plan = corvid_public_json::DecodePlan::from_text(plan)?;
                places.extend(corvid_public_json::decimal_places(arg, &plan.root, &plan.types_by_id(), &format!("/{index}")));
            }
        }
        Ok(places)
    }

    /// The tool name calls usually reach it by, `python:<module>.<member>`.
    /// Two declarations of one function that are not the same call go by
    /// names of their own, which the driver gives them.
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
///
/// Two calls that differ never share a name here: the program would run one
/// for the other. The driver tells such declarations apart when it lowers a
/// program, so meeting one is a fault in Corvid and stops loudly.
pub fn python_calls_from_ir(ir: &corvid_ir::IrFile) -> PythonCalls {
    let mut calls = PythonCalls::new();
    for (tool, spec) in python_call_declarations(ir) {
        let known = calls.entry(tool.name.clone()).or_insert_with(|| spec.clone());
        assert!(*known == spec, "internal compiler error: two different Python calls are both named `{}`", tool.name);
    }
    calls
}

/// Each imported Python function a lowered file declares, in the order it
/// holds them, and the call it makes.
pub fn python_call_declarations(ir: &corvid_ir::IrFile) -> Vec<(&corvid_ir::IrTool, PythonCallSpec)> {
    let types = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let exact = |tool: &corvid_ir::IrTool| -> Vec<Option<String>> {
        let plans: Vec<Option<String>> = tool.params.iter().map(|param| exact_plan(&param.ty, &types)).collect();
        if plans.iter().all(Option::is_none) { Vec::new() } else { plans }
    };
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
                exact: exact(tool),
            };
            Some((tool, spec))
        })
        .collect()
}

/// What finds the `Decimal`s in a value of type `ty`, or `None` when it
/// can hold none.
fn exact_plan(ty: &corvid_types::Type, types: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ir::IrType>) -> Option<String> {
    if !corvid_public_json::can_hold_a_decimal(ty, types) {
        return None;
    }
    let plan = corvid_public_json::DecodePlan {
        root: ty.clone(),
        types: corvid_public_json::reachable_types(ty, types).into_iter().cloned().collect(),
        shapes: BTreeMap::new(),
        owning_maps: Vec::new(),
    };
    Some(plan.to_text().unwrap_or_else(|why| panic!("internal compiler error: a Python parameter's type cannot be written: {why}")))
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
            exact: Vec::new(),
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
