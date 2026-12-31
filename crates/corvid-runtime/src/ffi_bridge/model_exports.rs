//! Local model calls from native code.
//!
//! A native program embeds each model it imports: the import's alias, the
//! module that declares it, the file's path from the source, and the
//! SHA-256 of the file the program was compiled against. Its `main`, or a
//! library's first call, registers them through
//! [`corvid_register_local_models`]. When the runtime is built they are
//! opened beside the binary, where `corvid build` places them. A file that
//! is missing, or that is not the one compiled against, stops the program
//! before it runs, naming the import and the path, because native code was
//! specialised to that file's signature. A call goes through
//! `Runtime::call_model`, the interpreter's own path, so the check of its
//! inputs, its trace events and its replay are one implementation.
//! (`docs/proposals/native-local-models.md`)

#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use corvid_models::{LoadedModel, TensorValue};
use serde::Deserialize;

/// One model a native program imports, as the compiler embeds it.
#[derive(Debug, Clone, Deserialize)]
pub struct NativeModelImport {
    /// The name the program calls it by.
    pub alias: String,
    /// The module that imports it, empty for the program's own file.
    #[serde(default)]
    pub declared_in: String,
    /// The file's path from the program's source, which is where the build
    /// places it beside the binary.
    pub path: String,
    /// The SHA-256 of the file the program was compiled against.
    pub sha256: String,
}

/// The model imports a native program embeds, as JSON, from the models the
/// driver opened when it checked the program; `None` when it imports none.
/// The kinds native code calls are embedded: a tensor model, a tokenizer,
/// a local embedding model or a GGUF language model prompts route to,
/// whether the program's own file or an imported module imports it, each
/// under the key and path
/// `corvid_ir::native_model_place` gives.
pub fn native_model_imports_json(ir: &corvid_ir::IrFile) -> Option<String> {
    let imports: Vec<serde_json::Value> = ir
        .imports
        .iter()
        .filter_map(|import| match (&import.model, &import.alias) {
            (Some(model @ (LoadedModel::Tensors(_) | LoadedModel::Tokenizer(_) | LoadedModel::Embedder(_) | LoadedModel::Language(_))), Some(alias)) => {
                let (declared_in, path) = corvid_ir::native_model_place(ir.root_dir.as_deref(), import)?;
                Some(serde_json::json!({
                    "alias": alias,
                    "declared_in": declared_in,
                    "path": path,
                    "sha256": model.identity().sha256,
                }))
            }
            _ => None,
        })
        .collect();
    (!imports.is_empty()).then(|| serde_json::Value::Array(imports).to_string())
}

static REGISTERED: OnceLock<Vec<NativeModelImport>> = OnceLock::new();
static OPENED: OnceLock<HashMap<(String, String), (LoadedModel, String)>> = OnceLock::new();

/// Install the models a native program imports. The first call wins.
///
/// # Safety
/// `declaration` must be a live Corvid string holding the JSON list the
/// compiler wrote.
#[no_mangle]
pub unsafe extern "C" fn corvid_register_local_models(declaration: crate::abi::CorvidString) {
    if REGISTERED.get().is_some() {
        return;
    }
    // SAFETY: `declaration` is a live Corvid string (this function's contract), and `text`
    // is used only to parse, before this function returns.
    let text = unsafe { declaration.as_str() };
    let imports: Vec<NativeModelImport> = serde_json::from_str(text)
        .unwrap_or_else(|reason| panic!("internal compiler error: the embedded model imports do not read: {reason}"));
    let _ = REGISTERED.set(imports);
}

/// Where a binary looks for its models: the directory that holds it.
fn binary_directory() -> PathBuf {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)).unwrap_or_default()
}

/// Open every registered model beside the binary, on the backend the
/// `corvid.toml` beside it chooses, or say which one cannot be
/// opened and why.
pub fn open_models(
    imports: &[NativeModelImport],
    beside: &Path,
    config: Option<&corvid_types::CorvidConfig>,
) -> Result<HashMap<(String, String), (LoadedModel, String)>, String> {
    let mut opened = HashMap::new();
    for import in imports {
        let path = beside.join(&import.path);
        // Through the opener the driver uses, with the same backend choice.
        let file = corvid_types::open_model_on_chosen_backend(&path, &import.path, &import.alias, config).map_err(|error| {
            format!("the model `{}` cannot be opened at `{}`: {error}", import.alias, path.display())
        })?;
        if !file.identity().sha256.eq_ignore_ascii_case(&import.sha256) {
            return Err(format!(
                "the model `{}` at `{}` is not the file this program was compiled against: its SHA-256 is {}, but the program needs {}; place the original file there, or build the program again",
                import.alias,
                path.display(),
                file.identity().sha256,
                import.sha256
            ));
        }
        opened.insert((import.declared_in.clone(), import.alias.clone()), (file, import.alias.clone()));
    }
    Ok(opened)
}

/// Open the registered models when the runtime is built, stopping the
/// program, naming the model and the file, when one cannot be.
pub(super) fn open_registered_models() {
    if let Err(reason) = open_registered_models_beside(&binary_directory()) {
        say!("corvid: {reason}");
        super::process_end::end_process(1);
    }
}

/// Open the registered models a library imports, beside the library file,
/// when its runtime starts: a model that cannot be opened, or is not the
/// file the library was built against, is a configuration the library
/// refuses, returned by each call.
pub(super) fn open_library_models() -> Result<(), String> {
    if REGISTERED.get().is_none() || OPENED.get().is_some() {
        return Ok(());
    }
    let library = crate::catalog_c_api::current_library_path()
        .map_err(|error| format!("corvid: the library's models cannot be found: {error}"))?;
    let beside = library.parent().map(Path::to_path_buf).unwrap_or_default();
    open_registered_models_beside(&beside).map_err(|reason| format!("corvid: {reason}"))
}

fn open_registered_models_beside(beside: &Path) -> Result<(), String> {
    let Some(imports) = REGISTERED.get() else { return Ok(()) };
    // The `corvid.toml` the build placed beside the program says which
    // backend each model runs on, as it said when the program was checked,
    // unless the operator names another with `CORVID_CONFIG`, as every
    // other setting is read.
    let settings = crate::llm::answer_source::named_config().unwrap_or_else(|| beside.join("corvid.toml"));
    let config = corvid_types::CorvidConfig::load_from_path(&settings).map_err(|error| error.to_string())?;
    let opened = open_models(imports, beside, config.as_ref())?;
    let _ = OPENED.set(opened);
    Ok(())
}

/// Make each local embedding model the program imports one its `embed`
/// calls reach, as the interpreter registers it.
pub(super) fn register_opened_embedders(runtime: &crate::Runtime) {
    for (model, name) in OPENED.get().into_iter().flat_map(|opened| opened.values()) {
        match model {
            LoadedModel::Embedder(encoder) => runtime.register_local_embedding_model(name, encoder.clone()),
            // A GGUF model answers the prompts routed to it by the name it
            // is imported as, as on the interpreter. Native code
            // runs only models the program's own file imports, whose
            // prompts are declared in that file too (`declared_in: None`).
            LoadedModel::Language(file) => runtime.register_local_language_model(name, file.clone(), None),
            _ => {}
        }
    }
}

/// `model.embed(text)`: the vector as a new native tensor, from
/// `Runtime::embed`, the interpreter's path, for a hosted model the program
/// declares and a local one it imports alike. A failure stops the program
/// with the interpreter's message.
///
/// # Safety
/// Both must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_embed(model: crate::abi::CorvidString, text: crate::abi::CorvidString) -> *mut c_void {
    // SAFETY: `model` and `text` are live Corvid strings, as this function's `# Safety`
    // requires; each is copied into a Rust `String` before anything else runs.
    let model = unsafe { model.as_str() }.to_string();
    // SAFETY: as for `model` just above.
    let text = unsafe { text.as_str() }.to_string();
    let state = super::state::bridge();
    let runtime = state.corvid_runtime();
    let embedded = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.embed(&model, &text).await });
    match embedded {
        Ok(vector) => super::tensor_object::new_tensor_object(Arc::new(vector)),
        // Inside a library a hoisted call's failure returns to the host;
        // the null tensor is never read.
        Err(error) => super::outage::held_or_trap(&error),
    }
}

/// The opened model `alias`, imported by `declared_in`, and the name the
/// program calls it by. One the program calls but never registered is a
/// compiler bug.
///
/// # Safety
/// Both must be live Corvid strings.
unsafe fn opened(alias: crate::abi::CorvidString, declared_in: crate::abi::CorvidString) -> (LoadedModel, String) {
    // SAFETY: `alias` and `declared_in` are live Corvid strings (this function's contract);
    // each is copied into a Rust `String` at once.
    let alias = unsafe { alias.as_str() }.to_string();
    // SAFETY: as for `alias` just above.
    let declared_in = unsafe { declared_in.as_str() }.to_string();
    OPENED.get().and_then(|opened| opened.get(&(declared_in, alias.clone()))).cloned().unwrap_or_else(|| {
        say!("corvid: internal compiler error: the model `{alias}` was called but never opened");
        std::process::abort()
    })
}

/// Run `tok.encode(text)`, `tok.decode(ids)` or `tok.count(text)` on the
/// tokenizer `alias` through `Runtime::call_tokenizer`, the interpreter's
/// path, so its trace and replay are one implementation. A failure stops
/// the program with the interpreter's message.
///
/// # Safety
/// `alias` and `declared_in` must be live Corvid strings.
unsafe fn run_tokenizer(
    alias: crate::abi::CorvidString,
    declared_in: crate::abi::CorvidString,
    operation: corvid_models::TokenizerOperation,
    input: crate::TokenizerInput,
) -> Option<crate::TokenizerOutput> {
    // SAFETY: `alias` and `declared_in` are live Corvid strings, as this function's
    // `# Safety` requires, which is all `opened` asks.
    let (model, name) = unsafe { opened(alias, declared_in) };
    let LoadedModel::Tokenizer(file) = model else {
        say!("corvid: internal compiler error: `{name}` was used as a tokenizer but is not one");
        std::process::abort()
    };
    let state = super::state::bridge();
    let runtime = state.corvid_runtime();
    let called = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.call_tokenizer(&name, file, operation, input).await });
    // Inside a library a hoisted call's failure is held, and the caller
    // returns zero bits nobody reads.
    match called {
        Ok(output) => Some(output),
        Err(error) if super::outage::hold_runtime_error(&error) => None,
        Err(error) => super::native_scalar::runtime_trap(&error),
    }
}

/// `tok.encode(text)`: the ids, a new native `Int64` tensor.
///
/// # Safety
/// The three must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_tokenizer_encode(
    alias: crate::abi::CorvidString,
    declared_in: crate::abi::CorvidString,
    text: crate::abi::CorvidString,
) -> *mut c_void {
    use crate::{TokenizerInput, TokenizerOutput};
    // SAFETY: `text` is a live Corvid string, as this function's `# Safety` requires; it is
    // copied into a Rust `String` at once.
    let input = TokenizerInput::Text(unsafe { text.as_str() }.to_string());
    // SAFETY: `alias` and `declared_in` are live Corvid strings, as this function's
    // `# Safety` requires, which is what `run_tokenizer` asks.
    match unsafe { run_tokenizer(alias, declared_in, corvid_models::TokenizerOperation::Encode, input) } {
        None => std::ptr::null_mut(),
        Some(TokenizerOutput::Ids(ids)) => super::tensor_object::new_tensor_object(Arc::new(ids)),
        Some(other) => super::native_scalar::runtime_trap(&format!("internal compiler error: `encode` answered {other:?}")),
    }
}


/// `tok.decode(ids)`: the text, a new Corvid string.
///
/// # Safety
/// `alias` and `declared_in` must be live Corvid strings, `ids` a live
/// native tensor.
#[no_mangle]
pub unsafe extern "C" fn corvid_tokenizer_decode(
    alias: crate::abi::CorvidString,
    declared_in: crate::abi::CorvidString,
    ids: *const c_void,
) -> crate::abi::CorvidString {
    use crate::{TokenizerInput, TokenizerOutput};
    // SAFETY: `ids` is a live native tensor, as this function's `# Safety` requires; the
    // borrowed tensor is cloned at once, so the reference does not outlive this line.
    let input = TokenizerInput::Ids(unsafe { super::tensor_object::tensor_of(ids) }.as_ref().clone());
    // SAFETY: `alias` and `declared_in` are live Corvid strings, as this function's
    // `# Safety` requires, which is what `run_tokenizer` asks.
    match unsafe { run_tokenizer(alias, declared_in, corvid_models::TokenizerOperation::Decode, input) } {
        None => super::strings::string_from_rust(String::new()),
        Some(TokenizerOutput::Text(text)) => super::strings::string_from_rust(text),
        Some(other) => super::native_scalar::runtime_trap(&format!("internal compiler error: `decode` answered {other:?}")),
    }
}

/// `tok.count(text)`: how many tokens the text is.
///
/// # Safety
/// The three must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_tokenizer_count(
    alias: crate::abi::CorvidString,
    declared_in: crate::abi::CorvidString,
    text: crate::abi::CorvidString,
) -> i64 {
    use crate::{TokenizerInput, TokenizerOutput};
    // SAFETY: `text` is a live Corvid string, as this function's `# Safety` requires; it is
    // copied into a Rust `String` at once.
    let input = TokenizerInput::Text(unsafe { text.as_str() }.to_string());
    // SAFETY: `alias` and `declared_in` are live Corvid strings, as this function's
    // `# Safety` requires, which is what `run_tokenizer` asks.
    match unsafe { run_tokenizer(alias, declared_in, corvid_models::TokenizerOperation::Count, input) } {
        None => 0,
        Some(TokenizerOutput::Count(count)) => count,
        Some(other) => super::native_scalar::runtime_trap(&format!("internal compiler error: `count` answered {other:?}")),
    }
}

/// Run the model `alias`, imported by `declared_in`, on `count` native
/// tensors at `inputs`, through `Runtime::call_model`; its outputs, named
/// as the file names them. A call the model refuses, or that fails, stops
/// the program with the interpreter's message.
///
/// # Safety
/// `alias` and `declared_in` must be live Corvid strings, and `inputs`
/// must point to `count` live native tensor objects.
unsafe fn run_model(
    alias: crate::abi::CorvidString,
    declared_in: crate::abi::CorvidString,
    inputs: *const *const c_void,
    count: i64,
) -> Option<Vec<(String, TensorValue)>> {
    // SAFETY: `alias` and `declared_in` are live Corvid strings, as this function's
    // `# Safety` requires, which is all `opened` asks.
    let (model, name) = unsafe { opened(alias, declared_in) };
    let LoadedModel::Tensors(file) = model else {
        say!("corvid: internal compiler error: `{name}` was called as a model but is not one");
        std::process::abort()
    };
    let inputs: Vec<TensorValue> = (0..count.max(0) as usize)
        // SAFETY: `inputs` points to `count` live native tensor objects (this function's
        // contract) and `index` is below `count`; each borrowed tensor is cloned at once.
        .map(|index| unsafe { super::tensor_object::tensor_of(*inputs.add(index)) }.as_ref().clone())
        .collect();
    let names: Vec<String> = file.signature().outputs.iter().map(|output| output.name.clone()).collect();
    let state = super::state::bridge();
    let runtime = state.corvid_runtime();
    // Within the deadline of any `try ... timeout` around the call.
    let model = name.clone();
    let called = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.call_model(&model, file, inputs).await });
    match called {
        Ok(outputs) if outputs.len() == names.len() => Some(names.into_iter().zip(outputs).collect()),
        Ok(outputs) => super::native_scalar::runtime_trap(&format!(
            "internal compiler error: the model `{name}` gave {} outputs where its file declares {}",
            outputs.len(),
            names.len()
        )),
        // Inside a library a hoisted call's failure is held, and the caller
        // returns zero bits nobody reads.
        Err(error) if super::outage::hold_runtime_error(&error) => None,
        Err(error) => super::native_scalar::runtime_trap(&error),
    }
}

/// `detector(x)` for a model with several outputs: its
/// `detector.Outputs` record, built from the decode plan of the record
/// native code holds it as, with a field per output in the file's order.
/// An output that does not fit its declared tensor type stops the program,
/// naming the model.
///
/// # Safety
/// As for [`corvid_model_call`]; `plan`, `plan_len` and `typeinfos` as for
/// `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_model_call_record(
    alias: crate::abi::CorvidString,
    declared_in: crate::abi::CorvidString,
    inputs: *const *const c_void,
    count: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> i64 {
    // SAFETY: `alias` is a live Corvid string, as this function's `# Safety` requires (by way
    // of `corvid_model_call`'s); it is copied into a Rust `String` at once.
    let model = unsafe { alias.as_str() }.to_string();
    // SAFETY: `alias`, `declared_in`, `inputs` and `count` meet `run_model`'s contract, the
    // same one `corvid_model_call` states and this function's `# Safety` takes on.
    let Some(outputs) = (unsafe { run_model(alias, declared_in, inputs, count) }) else { return 0 };
    // The record's fields name the outputs in the file's order, as the
    // import's `output` lines name them; the trace kept the file's names.
    // SAFETY: `plan` and `plan_len` are a compiler-written decode plan, as this function's
    // `# Safety` requires, which is what `record_field_names` asks.
    let fields = unsafe { super::typed_json::record_field_names(plan, plan_len) }
        .filter(|fields| fields.len() == outputs.len())
        .unwrap_or_else(|| outputs.iter().map(|(name, _)| name.clone()).collect());
    let record: serde_json::Map<String, serde_json::Value> =
        fields.into_iter().zip(&outputs).map(|(field, (_, tensor))| (field, tensor.to_json())).collect();
    // SAFETY: `plan`, `plan_len` and `typeinfos` are as `corvid_json_decode_typed` requires,
    // by this function's `# Safety`, which is what `native_value_from_json_checked` asks.
    match unsafe { super::typed_json::native_value_from_json_checked(&serde_json::Value::Object(record), plan, plan_len, typeinfos) } {
        Ok(bits) => bits,
        Err(reason) => super::native_scalar::runtime_trap(&format!("the model `{model}` answered with outputs that do not fit `{model}.Outputs`: {reason}")),
    }
}

/// `scorer(x)` for a model with one output: run the model `alias`,
/// imported by `declared_in` (empty for the program's own file), on the
/// `count` native tensors at `inputs`, and return its output as a new
/// native tensor. A call the model refuses, or that fails, stops the
/// program with the interpreter's message.
///
/// # Safety
/// `alias` and `declared_in` must be live Corvid strings, and `inputs`
/// must point to `count` live native tensor objects.
#[no_mangle]
pub unsafe extern "C" fn corvid_model_call(
    alias: crate::abi::CorvidString,
    declared_in: crate::abi::CorvidString,
    inputs: *const *const c_void,
    count: i64,
) -> *mut c_void {
    // SAFETY: `alias`, `declared_in`, `inputs` and `count` meet this function's `# Safety`,
    // which is `run_model`'s contract word for word.
    let Some(mut outputs) = (unsafe { run_model(alias, declared_in, inputs, count) }) else { return std::ptr::null_mut() };
    if outputs.len() != 1 {
        super::native_scalar::runtime_trap(&format!("internal compiler error: a call compiled for one output got {}", outputs.len()));
    }
    super::tensor_object::new_tensor_object(Arc::new(outputs.remove(0).1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn import(path: &str, sha256: &str) -> NativeModelImport {
        NativeModelImport { alias: "scorer".into(), declared_in: String::new(), path: path.into(), sha256: sha256.into() }
    }

    /// A model missing beside the binary stops it, naming the model and the
    /// path it looked at.
    #[test]
    fn a_missing_model_is_refused_with_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let error = open_models(&[import("models/linear.onnx", "00")], dir.path(), None).unwrap_err();
        assert!(error.contains("the model `scorer` cannot be opened at"), "{error}");
        assert!(error.contains("models/linear.onnx"), "{error}");
    }

    /// The file the program was compiled against opens; any other file is
    /// refused by its SHA-256, even with the same name.
    #[cfg(feature = "local-models")]
    #[test]
    fn only_the_file_compiled_against_opens() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        let bytes = corvid_models::testing::linear_model();
        std::fs::write(dir.path().join("models/linear.onnx"), &bytes).unwrap();
        let sha = corvid_models::sha256_hex(&bytes);
        let opened = open_models(&[import("models/linear.onnx", &sha)], dir.path(), None).expect("the original file opens");
        assert!(opened.contains_key(&(String::new(), "scorer".to_string())));
        let error = open_models(&[import("models/linear.onnx", &"0".repeat(64))], dir.path(), None).unwrap_err();
        assert!(error.contains("is not the file this program was compiled against"), "{error}");
    }
}
