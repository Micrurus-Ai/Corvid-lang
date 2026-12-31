//! Calls to imported Python functions on `Runtime`: the installed specs,
//! the start check, and the call itself. `call_tool` routes every
//! `python:` name here after its replay and journal steps, so the
//! interpreter and a built program make the same call.

use crate::errors::RuntimeError;
use crate::python_calls::{PythonCallSpec, PythonCalls};

use super::Runtime;

impl Runtime {
    /// Install the Python functions of a program this runtime runs, beside
    /// any already installed. The interpreter calls it with
    /// `python_calls_from_ir` for the program it starts, so every command
    /// that runs a program reaches its Python calls, whichever runtime it
    /// built.
    pub fn install_python_calls(&self, calls: PythonCalls) {
        if calls.is_empty() {
            return;
        }
        {
            let installed = self.python_calls.read().expect("Python calls lock poisoned");
            if calls.iter().all(|(name, spec)| installed.get(name) == Some(spec)) {
                return;
            }
        }
        self.python_calls.write().expect("Python calls lock poisoned").extend(calls);
    }

    /// The installed spec for the call named `name`.
    pub(crate) fn python_call(&self, name: &str) -> Option<PythonCallSpec> {
        self.python_calls.read().expect("Python calls lock poisoned").get(name).cloned()
    }

    /// Checks, before the program does any work, that this machine has
    /// what its Python calls need ([`crate::python_calls::start_check`]).
    /// `corvid serve` and `corvid run` call it once the runtime is built,
    /// and a built program calls it before it starts. A replay is served
    /// from its recording and runs no Python, so it needs none: the check
    /// passes without looking.
    pub fn check_python_at_start(&self) -> Result<(), RuntimeError> {
        if self.is_replay_mode() {
            return Ok(());
        }
        let calls = self.python_calls.read().expect("Python calls lock poisoned").clone();
        if calls.is_empty() {
            return Ok(());
        }
        self.declare_python_library()?;
        crate::python_calls::start_check(&calls)
    }

    /// Hands the Python library the program's `corvid.toml` declares to the
    /// plugin loader, before anything opens Python, or refuses with why the
    /// line cannot be used. Both engines reach Python only after this, so a
    /// declared library is the one opened on either
    /// (`crate::python_library`).
    fn declare_python_library(&self) -> Result<(), RuntimeError> {
        match &self.python_library {
            Err(reason) => Err(RuntimeError::PythonUnavailable { reason: reason.clone() }),
            Ok(None) => Ok(()),
            #[cfg(feature = "python")]
            Ok(Some(declared)) => {
                crate::python_plugin::declare_library(declared.clone());
                Ok(())
            }
            #[cfg(not(feature = "python"))]
            Ok(Some(_)) => Ok(()),
        }
    }

    /// Make the call `name`, whose spec is `spec`: the effect policy, the
    /// call on the Python thread, and what the declared return type makes
    /// of Python's answer. An exception a `Result<T, String>` holds is its
    /// `Err`, with every secret the function was given taken out of
    /// Python's words.
    pub(super) async fn dispatch_python_call(
        &self,
        name: &str,
        spec: PythonCallSpec,
        args: &[serde_json::Value],
        revealed: Option<&crate::RevealedToolArguments>,
    ) -> Result<serde_json::Value, RuntimeError> {
        // A built server's route runner makes its first call with no start
        // check of its own, so the declaration is handed over here too.
        self.declare_python_library()?;
        #[cfg(feature = "python")]
        {
            let policy = crate::PythonSandboxProfile::new(spec.effects.iter().cloned());
            let returns = spec.returns;
            let exact = spec.exact_places(args).map_err(|why| RuntimeError::ToolFailed { tool: name.into(), message: why })?;
            let args = args.to_vec();
            let called = tokio::task::spawn_blocking(move || {
                crate::PythonRuntime::new().call(
                    &spec.module,
                    spec.file.as_ref().map(|file| file.path.as_path()),
                    &spec.member,
                    &args,
                    &exact,
                    &policy,
                    true,
                )
            })
            .await
            .map_err(|e| RuntimeError::ToolFailed { tool: name.into(), message: e.to_string() })?;
            match called {
                Ok(Ok(value)) => Ok(returns.answer(value)),
                // The program receives these words, so a secret the
                // function was given is taken out of them, as it is from a
                // failure.
                Ok(Err(raised)) if returns == crate::PythonReturns::ResultWithText => {
                    let line = revealed.map_or(raised.line.clone(), |revealed| revealed.scrub_text(&raised.line));
                    Ok(serde_json::json!({ "tag": "err", "err": line }))
                }
                Ok(Err(raised)) => Err(raised.failure),
                Err(failure) => Err(failure),
            }
        }
        #[cfg(not(feature = "python"))]
        {
            let _ = (spec, args, revealed);
            Err(RuntimeError::ToolFailed { tool: name.into(), message: "this runtime was built without Python support".into() })
        }
    }
}

/// The failure of a `python:` call this runtime has no spec for. Both
/// engines install every call the program imports before it runs, so this
/// is a fault in whatever built the runtime, never in the program.
pub(super) fn not_installed(name: &str) -> RuntimeError {
    RuntimeError::ToolFailed {
        tool: name.into(),
        message: "this Python function was not set up before the program ran. That is a fault in Corvid, not in the \
                  program: please report it"
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use crate::python_calls::{PythonCallSpec, PythonCalls};
    use crate::{PythonReturns, Runtime};

    fn missing_module() -> PythonCalls {
        let spec = PythonCallSpec {
            module: "corvid_no_such_module".into(),
            member: "f".into(),
            file: None,
            effects: Vec::new(),
            returns: PythonReturns::Value,
            exact: Vec::new(),
        };
        [(spec.tool_name(), spec)].into()
    }

    /// A replay runs no Python, so a program replays on a machine missing
    /// what its Python calls need; the same calls refuse a live start.
    #[tokio::test]
    async fn a_replay_skips_the_python_start_check() {
        let dir = tempfile::tempdir().unwrap();
        let recording = Runtime::builder()
            .trace_to(dir.path())
            .tool("echo", |args| async move { Ok(args[0].clone()) })
            .build();
        recording.call_tool("echo", vec![serde_json::json!(1)]).await.unwrap();
        let path = recording.tracer().path().to_path_buf();
        drop(recording);

        let replay = Runtime::builder().replay_from(&path).python_calls(missing_module()).build();
        assert!(replay.is_replay_mode());
        replay.check_python_at_start().expect("a replay needs no Python");

        let live = Runtime::builder().python_calls(missing_module()).build();
        assert!(live.check_python_at_start().is_err(), "a live start needs the module");
    }
}
