//! Python tools for Corvid, as a shared library the runtime opens only
//! when a program calls Python (Python on demand).
//!
//! The boundary is one C function taking a JSON request and returning a
//! JSON reply, so the runtime links no Python and nothing above this
//! boundary changes:
//!
//! - `{"op":"call","module","file","function","args","exact","typed"}` calls
//!   `module.function(*args)`; a `file` is loaded by its path and `module`
//!   only names it in errors; `exact` lists the JSON pointers into `args`
//!   where the text is a `Decimal`, which the function is given as a
//!   `decimal.Decimal`; `typed` decodes through `json.dumps`, so a
//!   value that is not JSON-shaped is refused by Python's own encoder.
//! - `{"op":"check","modules","files"}` asks, before a program starts,
//!   whether each installed module, and each module a project file
//!   imports at its top level, can be found, running none of their code.
//!   It replies `{"python": {"version"}, "missing": [{"module",
//!   "imported_by", "beside"?}], "unreadable": [{"file", "problem"}]}`.
//! - `{"op":"load_tools","project_root","runtime_py"}` imports the
//!   project's `tools.py` and replies with the names its `@tool`
//!   decorators registered.
//! - `{"op":"invoke_tool","name","args"}` runs one of those tools to
//!   completion.
//!
//! A reply is `{"ok": value}` or `{"error": {"kind","module","function",
//! "traceback"}}`. The plugin uses only Python's stable ABI, so any Python
//! 3.8 or newer serves it.

mod error_stream;
mod printed;
mod process_end;

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::{Mutex, OnceLock};

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};
use pyo3::IntoPyObjectExt;
use serde_json::{json, Map, Number, Value};

/// The boundary's version. The runtime refuses a plugin whose version it
/// does not speak, by name, instead of misreading its replies. Version 4
/// added the `check` request, version 5 [`corvid_python_write_errors_to`], and
/// version 6 the `exact` places of a call.
pub const ABI_VERSION: u32 = 6;

#[no_mangle]
pub extern "C" fn corvid_python_abi() -> u32 {
    ABI_VERSION
}

/// Sends what Python writes to `sys.stderr` to `writer` from now on, and
/// says whether it does. A process with a writer is a server, so Python is
/// also held to what it may do to one ([`process_end`]). The writer gets UTF-8 text and its length, may be
/// called from any thread Python code runs on, and must not call Python.
#[no_mangle]
pub extern "C" fn corvid_python_write_errors_to(writer: error_stream::ErrorWriter) -> bool {
    printed::start_python();
    process_end::hold_in_a_server().and_then(|()| error_stream::write_through(writer)).is_ok()
}

/// Handles one JSON request; the reply must be released with
/// [`corvid_python_free`].
///
/// # Safety
/// `request` must be a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn corvid_python_request(request: *const c_char) -> *mut c_char {
    let reply = match unsafe { CStr::from_ptr(request) }.to_str().map_err(|e| e.to_string()).and_then(|text| {
        serde_json::from_str::<Value>(text).map_err(|e| e.to_string())
    }) {
        Ok(request) => handle(&request),
        Err(problem) => error_reply("request", "<parse>", format!("malformed request: {problem}"), "python_failed"),
    };
    CString::new(reply.to_string()).unwrap_or_default().into_raw()
}

/// Releases a reply from [`corvid_python_request`].
///
/// # Safety
/// `reply` must come from `corvid_python_request` and be freed once.
#[no_mangle]
pub unsafe extern "C" fn corvid_python_free(reply: *mut c_char) {
    if !reply.is_null() {
        drop(unsafe { CString::from_raw(reply) });
    }
}

fn handle(request: &Value) -> Value {
    printed::start_python();
    let reply = answer(request);
    printed::write_what_is_held();
    reply
}

fn answer(request: &Value) -> Value {
    let text = |key: &str| request.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let args: Vec<Value> = request.get("args").and_then(Value::as_array).cloned().unwrap_or_default();
    match request.get("op").and_then(Value::as_str) {
        Some("call") => {
            let typed = request.get("typed").and_then(Value::as_bool).unwrap_or(false);
            let exact: std::collections::HashSet<String> = request.get("exact").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            call(&text("module"), request.get("file").and_then(Value::as_str), &text("function"), &args, &exact, typed)
        }
        Some("check") => {
            let texts = |key: &str| -> Vec<String> {
                request.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
            };
            check(&texts("modules"), &texts("files"))
        }
        Some("load_tools") => load_tools(&text("project_root"), request.get("runtime_py").and_then(Value::as_str)),
        Some("invoke_tool") => invoke_tool(&text("name"), &args),
        other => error_reply("request", "<op>", format!("unknown request op {other:?}"), "python_failed"),
    }
}

fn error_reply(module: &str, function: &str, traceback: String, kind: &str) -> Value {
    json!({"error": {"kind": kind, "module": module, "function": function, "traceback": traceback}})
}

fn call(module: &str, file: Option<&str>, function: &str, args: &[Value], exact: &std::collections::HashSet<String>, typed: bool) -> Value {
    Python::attach(|py| {
        let mut raised = None;
        let mut returned = false;
        let result = (|| -> PyResult<Value> {
            let module_obj = match file {
                Some(file) => project_file(py, file)?,
                None => py.import(module)?.into_any(),
            };
            let function_obj = module_obj.getattr(function)?;
            let amounts = Amounts { exact, decimal: if exact.is_empty() { None } else { Some(py.import("decimal")?.getattr("Decimal")?) } };
            let py_args = args.iter().enumerate().map(|(index, arg)| json_to_py_with(py, arg, &amounts, &format!("/{index}"))).collect::<PyResult<Vec<_>>>()?;
            let result = function_obj.call1(PyTuple::new(py, py_args)?).inspect_err(|err| raised = exception_line(py, err))?;
            returned = true;
            if typed { typed_python_result(&result) } else { py_to_json(&result) }
        })();
        match result {
            Ok(value) => json!({ "ok": value }),
            Err(err) => {
                let traceback = format_python_error(py, &err).unwrap_or_else(|| err.to_string());
                let traceback = if returned {
                    // The function ran to its end: what is wrong is what
                    // it returned, and Python's lines about writing it say
                    // nothing of the function.
                    exception_line(py, &err).map(|line| line.split_once(": ").map_or(line.clone(), |(_, said)| said.to_string())).unwrap_or(traceback)
                } else if traceback.contains("Traceback") {
                    traceback
                } else {
                    format!("Traceback (most recent call last):\n{traceback}")
                };
                let mut reply = error_reply(module, function, traceback, "python_failed");
                if let Some(line) = raised {
                    reply["error"]["raised"] = json!(line);
                }
                reply
            }
        }
    })
}

/// What the function itself raised, in one line, as Python prints it:
/// `ValueError: the text`. `None` for what is not an `Exception`, such as
/// `SystemExit`: that asks the program to stop.
fn exception_line(py: Python<'_>, err: &PyErr) -> Option<String> {
    if !err.is_instance_of::<pyo3::exceptions::PyException>(py) {
        return None;
    }
    let name = err.get_type(py).getattr("__name__").ok()?.extract::<String>().ok()?;
    let text = err.value(py).str().ok().map(|text| text.to_string()).unwrap_or_default();
    Some(if text.is_empty() { name } else { format!("{name}: {text}") })
}

/// The project's own Python file, loaded once and kept.
fn project_file<'py>(py: Python<'py>, file: &str) -> PyResult<Bound<'py, PyAny>> {
    project_files(py)?.getattr("load")?.call1((file,))
}

/// The module [`PROJECT_FILE_LOADER`] defines, made once.
fn project_files(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    static LOADER: OnceLock<Py<PyModule>> = OnceLock::new();
    if LOADER.get().is_none() {
        let loader = PyModule::from_code(py, PROJECT_FILE_LOADER, c"<corvid>", c"corvid_project_files")?;
        let _ = LOADER.set(loader.unbind());
    }
    Ok(LOADER.get().expect("set above").bind(py).clone())
}

/// The start check's question: can each installed module in `modules`, and
/// each module a file in `files` imports at its top level, be found? It
/// runs none of their code. The reply names each one that cannot, and the
/// Python that answered.
fn check(modules: &[String], files: &[String]) -> Value {
    Python::attach(|py| {
        let result = (|| -> PyResult<Value> {
            let answer = project_files(py)?.getattr("check")?.call1((modules.to_vec(), files.to_vec()))?;
            let json: String = py.import("json")?.getattr("dumps")?.call1((answer,))?.extract()?;
            serde_json::from_str(&json).map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))
        })();
        match result {
            Ok(answer) => json!({ "ok": answer }),
            Err(err) => {
                let traceback = format_python_error(py, &err).unwrap_or_else(|| err.to_string());
                error_reply("check", "<check>", traceback, "python_failed")
            }
        }
    })
}

/// Loads a file by its path. Nothing joins `sys.path`, so a project's file
/// never stands in for an installed module, and the module is known by its
/// whole path, so two files of one name are two modules. The start check's
/// questions are here too, so a file beside a project file is named in the
/// same words when the check finds it and when a load meets it.
const PROJECT_FILE_LOADER: &CStr = cr#"
import importlib.util, os, sys, threading

lock = threading.RLock()

def load(path):
    name = "corvid project file " + path
    with lock:
        if name in sys.modules:
            return sys.modules[name]
        spec = importlib.util.spec_from_file_location(name, path)
        module = importlib.util.module_from_spec(spec)
        sys.modules[name] = module
        try:
            spec.loader.exec_module(module)
        except BaseException as error:
            del sys.modules[name]
            missing = error.name if isinstance(error, ModuleNotFoundError) else None
            if missing and is_beside(path, missing):
                raise ImportError(beside_sentence(path, missing)) from error
            raise
        return module

def is_beside(path, module):
    return os.path.exists(os.path.join(os.path.dirname(path), module.split(".")[0] + ".py"))

def beside_sentence(path, module):
    return (
        f"{os.path.basename(path)} imports `{module}`, a file beside it. A Python file that Corvid "
        f"imports by path can use installed modules, not the files beside it, for now. Put both in one "
        f"file, or install them as a package."
    )

def found(name):
    # Whether module `name` can be found, without running its code. A
    # dotted name is followed through each package's folders; a name a
    # module sets when it runs, such as `os.path`, is asked of Python
    # itself, which imports the parent to answer.
    parts = name.split(".")
    try:
        spec = importlib.util.find_spec(parts[0])
    except (ImportError, ValueError):
        return False
    folders = None if spec is None or spec.submodule_search_locations is None else list(spec.submodule_search_locations)
    for depth in range(1, len(parts)):
        if spec is None:
            return False
        if folders is None:
            try:
                return importlib.util.find_spec(name) is not None
            except (ImportError, ValueError):
                return False
        spec, folders = found_in(".".join(parts[: depth + 1]), folders)
    return spec is not None

def found_in(name, folders):
    # Module `name` in its package's `folders`, and the folders it holds
    # when it is a package itself. A package with no `__init__.py` is every
    # folder of its name, gathered here: Python's own list of them asks for
    # the parent package, which the check has not imported.
    import importlib.machinery, pkgutil
    nameless, gathered = None, []
    for folder in folders:
        finder = pkgutil.get_importer(folder)
        if finder is None:
            continue
        if hasattr(finder, "find_spec"):
            spec = finder.find_spec(name)
        else:
            # A zip file, before Python 3.10.
            spec = importlib.machinery.PathFinder.find_spec(name, [folder])
        if spec is None:
            continue
        if spec.loader is not None:
            inside = spec.submodule_search_locations
            return spec, None if inside is None else list(inside)
        nameless = spec
        gathered.extend(spec.submodule_search_locations or [])
    return nameless, gathered

def top_level_imports(path):
    # The installed modules a file imports at its top level, read with
    # Python's own parser and never run. An import inside `try` or `if` is
    # left out: the file has its own fallback there. A relative import
    # names no installed module.
    import ast
    with open(path, "rb") as source:
        tree = ast.parse(source.read(), filename=path)
    names = []
    for node in tree.body:
        if isinstance(node, ast.Import):
            names.extend(alias.name for alias in node.names)
        elif isinstance(node, ast.ImportFrom) and node.level == 0 and node.module and node.module != "__future__":
            names.append(node.module)
    return names

def check(modules, files):
    missing, unreadable = [], []
    for module in modules:
        if not found(module):
            missing.append({"module": module, "imported_by": None})
    for path in files:
        try:
            names = top_level_imports(path)
        except (OSError, SyntaxError, ValueError) as error:
            unreadable.append({"file": path, "problem": f"{type(error).__name__}: {error}"})
            continue
        for module in names:
            if found(module):
                continue
            entry = {"module": module, "imported_by": path}
            if is_beside(path, module):
                entry["beside"] = beside_sentence(path, module)
            missing.append(entry)
    version = ".".join(str(part) for part in sys.version_info[:3])
    return {"python": {"version": version}, "missing": missing, "unreadable": unreadable}
"#;

/// The tool callables `tools.py` registered, by name.
fn tools() -> &'static Mutex<HashMap<String, Py<PyAny>>> {
    static TOOLS: OnceLock<Mutex<HashMap<String, Py<PyAny>>>> = OnceLock::new();
    TOOLS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn load_tools(project_root: &str, runtime_py: Option<&str>) -> Value {
    Python::attach(|py| {
        let result = (|| -> PyResult<Vec<String>> {
            // `import tools` resolves to <project_root>/tools.py, and the
            // bundled `corvid_runtime` package (when found) comes first.
            let path = py.import("sys")?.getattr("path")?;
            path.call_method1("insert", (0, project_root))?;
            if let Some(runtime_py) = runtime_py {
                path.call_method1("insert", (0, runtime_py))?;
            }
            py.import("tools")?;
            let impls_obj = py.import("corvid_runtime.registry")?.getattr("_TOOL_IMPLS")?;
            let impls = impls_obj.cast::<PyDict>().map_err(|err| {
                pyo3::exceptions::PyTypeError::new_err(format!("corvid_runtime.registry._TOOL_IMPLS is not a dict: {err}"))
            })?;
            let mut names = Vec::new();
            let mut registered = tools().lock().expect("python tools lock");
            for (name_obj, fn_obj) in impls.iter() {
                let name: String = name_obj.extract()?;
                registered.insert(name.clone(), fn_obj.unbind());
                names.push(name);
            }
            Ok(names)
        })();
        match result {
            Ok(names) => json!({ "ok": names }),
            Err(err) => {
                let traceback = format_python_error(py, &err).unwrap_or_else(|| err.to_string());
                error_reply("tools", "<import>", traceback, "python_failed")
            }
        }
    })
}

fn invoke_tool(name: &str, args: &[Value]) -> Value {
    Python::attach(|py| {
        let callable = match tools().lock().expect("python tools lock").get(name) {
            Some(callable) => callable.clone_ref(py),
            None => return error_reply("tools", name, format!("no Python tool named `{name}` was loaded"), "tool_failed"),
        };
        let result = (|| -> PyResult<Value> {
            let py_args = args.iter().map(|arg| json_to_py(py, arg)).collect::<PyResult<Vec<_>>>()?;
            let tuple = PyTuple::new(py, py_args)?;
            let coro = py.import("corvid_runtime.registry")?.call_method1("invoke_tool", (callable.bind(py), tuple))?;
            let result = py.import("asyncio")?.call_method1("run", (coro,))?;
            py_to_json(&result)
        })();
        match result {
            Ok(value) => json!({ "ok": value }),
            Err(err) => {
                let traceback = format_python_error(py, &err).unwrap_or_else(|| err.to_string());
                error_reply("tools", name, format!("python dispatch error:\n{traceback}"), "tool_failed")
            }
        }
    })
}

/// The places in a call's arguments that hold a `Decimal`, and Python's own
/// class for one, imported when there is any.
struct Amounts<'a, 'py> {
    exact: &'a std::collections::HashSet<String>,
    decimal: Option<Bound<'py, PyAny>>,
}

/// [`json_to_py`] for an argument of a typed call: the text at each exact
/// place becomes a `decimal.Decimal`, which keeps every digit. `at` is the
/// JSON pointer to `value`.
fn json_to_py_with(py: Python<'_>, value: &Value, amounts: &Amounts<'_, '_>, at: &str) -> PyResult<Py<PyAny>> {
    let Some(decimal) = &amounts.decimal else { return json_to_py(py, value) };
    match value {
        Value::String(text) if amounts.exact.contains(at) => Ok(decimal.call1((text,))?.unbind()),
        Value::Array(values) => {
            let items = values.iter().enumerate().map(|(index, value)| json_to_py_with(py, value, amounts, &format!("{at}/{index}"))).collect::<PyResult<Vec<_>>>()?;
            Ok(PyList::new(py, items)?.into_any().unbind())
        }
        Value::Object(values) => {
            let dict = PyDict::new(py);
            for (key, value) in values {
                dict.set_item(key, json_to_py_with(py, value, amounts, &format!("{at}/{}", key.replace('~', "~0").replace('/', "~1")))?)?;
            }
            Ok(dict.into_any().unbind())
        }
        other => json_to_py(py, other),
    }
}

fn json_to_py(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
    Ok(match value {
        Value::Null => py.None(),
        Value::Bool(value) => value.into_py_any(py)?,
        Value::Number(value) => {
            if let Some(value) = value.as_i64() {
                value.into_py_any(py)?
            } else if let Some(value) = value.as_u64() {
                value.into_py_any(py)?
            } else if let Some(value) = value.as_f64() {
                value.into_py_any(py)?
            } else {
                py.None()
            }
        }
        Value::String(value) => value.into_py_any(py)?,
        Value::Array(values) => {
            let items = values.iter().map(|value| json_to_py(py, value)).collect::<PyResult<Vec<_>>>()?;
            PyList::new(py, items)?.into_any().unbind()
        }
        Value::Object(values) => {
            let dict = PyDict::new(py);
            for (key, value) in values {
                dict.set_item(key, json_to_py(py, value)?)?;
            }
            dict.into_any().unbind()
        }
    })
}

/// A typed import accepts JSON-shaped Python values, and a
/// `decimal.Decimal`, which is written as its exact text. Python's encoder
/// diagnoses cycles before the declared type is decoded, and a value of
/// any other kind is refused by name ([`ANSWER_WRITER`]).
fn typed_python_result(value: &Bound<'_, PyAny>) -> PyResult<Value> {
    let py = value.py();
    static WRITER: OnceLock<Py<PyModule>> = OnceLock::new();
    if WRITER.get().is_none() {
        let writer = PyModule::from_code(py, ANSWER_WRITER, c"<corvid>", c"corvid_answer_writer")?;
        let _ = WRITER.set(writer.unbind());
    }
    let json: String = WRITER.get().expect("set above").bind(py).getattr("write")?.call1((value,))?.extract()?;
    // Python's encoder writes two things JSON's reader refuses: a whole
    // number past any range, and half of a character.
    // Anything else it says is passed on.
    serde_json::from_str(&json).map_err(|error| {
        let said = error.to_string();
        pyo3::exceptions::PyValueError::new_err(if said.starts_with("number out of range") {
            "the function returned a whole number too large for Corvid".to_string()
        } else if said.contains("surrogate") || said.contains("hex escape") {
            "the function returned text that is not valid Unicode: it holds half of a character".to_string()
        } else if said.starts_with("recursion limit exceeded") {
            "the function returned lists or dicts nested more than 127 deep, which Corvid does not read".to_string()
        } else {
            format!("the function returned a value Corvid cannot read: {said}")
        })
    })
}

/// Writes what a function returned as JSON. An amount is written in plain
/// digits: `str` may write one with an exponent (`1E+3`), which is not a
/// `Decimal`'s text.
const ANSWER_WRITER: &CStr = cr#"
import decimal, json

def other(value):
    if isinstance(value, decimal.Decimal):
        if not value.is_finite():
            raise ValueError(f"the function returned the amount {value}, which is not a number")
        return format(value, "f")
    kind = type(value).__name__
    hints = {
        "set": "; return a list",
        "frozenset": "; return a list",
        "generator": "; return a list",
        "bytes": "; return its text, such as value.decode()",
        "date": "; return its text, such as value.isoformat()",
        "datetime": "; return its text, such as value.isoformat()",
    }
    raise TypeError(f"the function returned a value of Python's type `{kind}`, which Corvid cannot read{hints.get(kind, '')}")

def write(value):
    try:
        return json.dumps(value, allow_nan=False, default=other)
    except ValueError as error:
        # Python's own words are about JSON, which the function's author
        # never wrote.
        if "JSON compliant" in str(error):
            raise ValueError("the function returned a float that is not a number (NaN) or is infinite; check it first and return None, or raise an exception that says why") from None
        raise
"#;

fn py_to_json(value: &Bound<'_, PyAny>) -> PyResult<Value> {
    if value.is_none() {
        return Ok(Value::Null);
    }
    if let Ok(value) = value.extract::<bool>() {
        return Ok(Value::Bool(value));
    }
    if let Ok(value) = value.extract::<i64>() {
        return Ok(Value::Number(value.into()));
    }
    if let Ok(value) = value.extract::<u64>() {
        return Ok(Value::Number(value.into()));
    }
    if let Ok(value) = value.extract::<f64>() {
        if let Some(number) = Number::from_f64(value) {
            return Ok(Value::Number(number));
        }
    }
    if let Ok(value) = value.extract::<String>() {
        return Ok(Value::String(value));
    }
    if let Ok(dict) = value.cast::<PyDict>() {
        let mut object = Map::new();
        for (key, value) in dict.iter() {
            object.insert(key.extract::<String>()?, py_to_json(&value)?);
        }
        return Ok(Value::Object(object));
    }
    if let Ok(list) = value.cast::<PyList>() {
        return list.iter().map(|item| py_to_json(&item)).collect::<PyResult<Vec<_>>>().map(Value::Array);
    }
    if let Ok(tuple) = value.cast::<PyTuple>() {
        return tuple.iter().map(|item| py_to_json(&item)).collect::<PyResult<Vec<_>>>().map(Value::Array);
    }
    Ok(Value::String(value.str()?.to_string()))
}

fn format_python_error(py: Python<'_>, err: &PyErr) -> Option<String> {
    let formatted = py
        .import("traceback")
        .ok()?
        .getattr("format_exception")
        .ok()?
        .call1((err.get_type(py), err.value(py), err.traceback(py)))
        .ok()?;
    Some(formatted.extract::<Vec<String>>().ok()?.join(""))
}
