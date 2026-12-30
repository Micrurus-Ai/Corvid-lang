//! Python calls from Corvid programs (`import python "module"`), through
//! the `corvid_python` plugin the runtime loads on the first call (Python
//! on demand). The effect policy is checked here, before a request is
//! sent, so a refused call never reaches Python.

use crate::errors::RuntimeError;
use crate::python_plugin;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Debug, Clone, Default)]
pub struct PythonRuntime;

impl PythonRuntime {
    pub fn new() -> Self {
        Self
    }

    pub fn call_function(&self, module: &str, function: &str, args: &[Value]) -> Result<Value, RuntimeError> {
        self.call_function_with_policy(module, function, args, &PythonSandboxProfile::unsafe_all())
    }

    pub fn call_function_with_policy(
        &self,
        module: &str,
        function: &str,
        args: &[Value],
        policy: &PythonSandboxProfile,
    ) -> Result<Value, RuntimeError> {
        self.call(module, None, function, args, &[], policy, false)?.map_err(|raised| raised.failure)
    }

    /// `typed` decodes the result through Python's `json.dumps`, so a value
    /// that is not JSON-shaped is refused by Python's own encoder. `file` is
    /// the project's own Python file, which is loaded by its path; without
    /// one, `module` is an installed module. The inner error is an
    /// exception the function raised, which a declared `Result` can hold;
    /// every other failure is the outer one.
    pub(crate) fn call(
        &self,
        module: &str,
        file: Option<&std::path::Path>,
        function: &str,
        args: &[Value],
        exact: &[String],
        policy: &PythonSandboxProfile,
        typed: bool,
    ) -> Result<Result<Value, PythonRaised>, RuntimeError> {
        // The policy knows Python's own modules by name. A project's file is
        // not one of them, whatever it is called.
        if file.is_none() {
            policy.check_call(module, function)?;
        }
        let request = json!({"op": "call", "module": module, "file": file.map(|file| file.to_string_lossy()), "function": function, "args": args, "exact": exact, "typed": typed});
        let error = match python_plugin::request(&request)? {
            Ok(value) => return Ok(Ok(value)),
            Err(error) => error,
        };
        let failure = RuntimeError::PythonFailed { module: error.module, function: error.function, traceback: error.traceback };
        match error.raised {
            Some(line) => Ok(Err(PythonRaised { line, failure })),
            None => Err(failure),
        }
    }
}

/// An exception a Python function raised.
pub(crate) struct PythonRaised {
    /// In one line, as Python prints it: `ValueError: the text`.
    pub line: String,
    /// The same as a failure of the run, with the traceback.
    pub failure: RuntimeError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonSandboxProfile {
    allowed_effects: HashSet<String>,
}

impl PythonSandboxProfile {
    pub fn new(effects: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            allowed_effects: effects.into_iter().map(Into::into).collect(),
        }
    }

    pub fn unsafe_all() -> Self {
        Self::new(["unsafe"])
    }

    pub fn allows(&self, effect: &str) -> bool {
        self.allowed_effects.contains("unsafe") || self.allowed_effects.contains(effect)
    }

    pub fn check_call(&self, module: &str, function: &str) -> Result<(), RuntimeError> {
        if let Some(effect) = required_effect_for_call(module, function) {
            if !self.allows(effect) {
                return Err(RuntimeError::PythonPolicyDenied {
                    module: module.to_string(),
                    function: function.to_string(),
                    required_effect: effect.to_string(),
                });
            }
        }
        Ok(())
    }
}

fn required_effect_for_call(module: &str, function: &str) -> Option<&'static str> {
    let root = module.split('.').next().unwrap_or(module);
    match root {
        "requests" | "httpx" | "aiohttp" | "socket" | "urllib" | "http" => Some("network"),
        "pathlib" | "glob" | "shutil" | "tempfile" => Some("filesystem"),
        "subprocess" => Some("subprocess"),
        "os" => match function {
            "getenv" | "putenv" | "unsetenv" | "environ" => Some("environment"),
            "system" | "spawnl" | "spawnle" | "spawnlp" | "spawnlpe" | "spawnv" | "spawnve"
            | "spawnvp" | "spawnvpe" => Some("subprocess"),
            _ => Some("filesystem"),
        },
        _ => None,
    }
}

