//! ONNX models run by ONNX Runtime (Native model inference N5a), for a
//! model `corvid.toml` names under `[models.backends]`. The library is
//! loaded at run time from the path the deployer names: nothing is
//! downloaded and no C++ is built. The signature is still read with tract
//! when the program is checked, so a call is typed the same on both.

use crate::model_file::ExecutionProvider;
use crate::tensor::{TensorData, TensorValue};
use ort::session::Session;
use ort::value::{DynValue, Tensor, TensorElementType, ValueType};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The one ONNX Runtime a process loads, and the library it came from.
static RUNTIME: OnceLock<Result<(PathBuf, ort::environment::Environment), String>> = OnceLock::new();

/// Load ONNX Runtime from `library`, once per process. A later call naming
/// another library is refused, because a process holds one.
pub fn load_onnx_runtime(library: &Path) -> Result<(), String> {
    let loaded = RUNTIME.get_or_init(|| {
        let environment = ort::init_from(library)
            .map_err(|error| format!("ONNX Runtime could not be loaded from `{}`: {error}", library.display()))?
            .with_name("corvid")
            .build()
            .map_err(|error| format!("ONNX Runtime from `{}` could not start: {error}", library.display()))?;
        Ok((library.to_path_buf(), environment))
    });
    match loaded {
        Ok((path, _)) if path == library => Ok(()),
        Ok((path, _)) => Err(format!(
            "ONNX Runtime is already loaded from `{}`; a program uses one library, not also `{}`",
            path.display(),
            library.display()
        )),
        Err(error) => Err(error.clone()),
    }
}

fn environment() -> Result<&'static ort::environment::Environment, String> {
    match RUNTIME.get() {
        Some(Ok((_, environment))) => Ok(environment),
        Some(Err(error)) => Err(error.clone()),
        None => Err("ONNX Runtime was not loaded before the model ran".to_string()),
    }
}

/// An ONNX model as an ONNX Runtime session, with its outputs in the
/// order the file declares them.
pub(crate) struct OrtModel {
    session: Mutex<Session>,
    inputs: Vec<String>,
    outputs: Vec<String>,
}

impl std::fmt::Debug for OrtModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OrtModel").field("inputs", &self.inputs).field("outputs", &self.outputs).finish()
    }
}

/// Whether the loaded library has each provider. A provider it was built
/// without stops the program before it starts, never skipped.
pub(crate) fn check_providers(providers: &[ExecutionProvider]) -> Result<(), String> {
    use ort::ep::ExecutionProvider as _;
    for provider in providers {
        let available = match provider {
            ExecutionProvider::Cpu => Ok(true),
            ExecutionProvider::CoreMl => ort::ep::CoreML::is_available(),
            ExecutionProvider::Cuda => ort::ep::CUDA::is_available(),
        }
        .map_err(|error| error.to_string())?;
        if !available {
            return Err(format!(
                "the ONNX Runtime library has no `{}` execution provider; install a build of ONNX Runtime that has it, or leave it out of `[models.onnxruntime] providers`",
                provider.name()
            ));
        }
    }
    Ok(())
}

impl OrtModel {
    pub(crate) fn new(bytes: &[u8], providers: &[ExecutionProvider]) -> Result<Self, String> {
        // Each provider must register, or the model is not built: a
        // provider is never skipped for the next one.
        let dispatch: Vec<ort::ep::ExecutionProviderDispatch> = providers
            .iter()
            .map(|provider| match provider {
                ExecutionProvider::Cpu => ort::ep::CPU::default().build().error_on_failure(),
                ExecutionProvider::CoreMl => ort::ep::CoreML::default().build().error_on_failure(),
                ExecutionProvider::Cuda => ort::ep::CUDA::default().build().error_on_failure(),
            })
            .collect();
        let session = Session::builder(environment()?)
            .and_then(|builder| builder.with_execution_providers(dispatch).map_err(Into::into))
            .and_then(|mut builder| builder.commit_from_memory(bytes))
            .map_err(|error| format!("ONNX Runtime cannot build the model: {error}"))?;
        let inputs = session.inputs().iter().map(|input| input.name().to_string()).collect();
        let outputs = session.outputs().iter().map(|output| output.name().to_string()).collect();
        Ok(OrtModel { session: Mutex::new(session), inputs, outputs })
    }

    /// Run on `inputs`, already checked against the signature, one per
    /// declared input in order.
    pub(crate) fn run(&self, inputs: &[TensorValue]) -> Result<Vec<TensorValue>, String> {
        let values = self
            .inputs
            .iter()
            .zip(inputs)
            .map(|(name, value)| to_ort(value).map(|value| (name.clone(), value)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut session = self.session.lock().map_err(|_| "an earlier run of the model failed".to_string())?;
        let outputs = session.run(values).map_err(|error| error.to_string())?;
        self.outputs
            .iter()
            .map(|name| {
                let value = outputs.get(name).ok_or_else(|| format!("ONNX Runtime returned no output `{name}`"))?;
                from_ort(value)
            })
            .collect()
    }
}

fn to_ort(value: &TensorValue) -> Result<DynValue, String> {
    let shape: Vec<i64> = value
        .shape
        .iter()
        .map(|size| i64::try_from(*size).map_err(|_| format!("a size of {size} is too large for ONNX Runtime")))
        .collect::<Result<_, _>>()?;
    let tensor = match &value.data {
        TensorData::Float32(data) => Tensor::from_array((shape, data.clone())).map(|t| t.into_dyn()),
        TensorData::Float64(data) => Tensor::from_array((shape, data.clone())).map(|t| t.into_dyn()),
        TensorData::Int64(data) => Tensor::from_array((shape, data.clone())).map(|t| t.into_dyn()),
        TensorData::Int32(data) => Tensor::from_array((shape, data.clone())).map(|t| t.into_dyn()),
        TensorData::Bool(data) => Tensor::from_array((shape, data.clone())).map(|t| t.into_dyn()),
    };
    tensor.map_err(|error| error.to_string())
}

fn from_ort(value: &DynValue) -> Result<TensorValue, String> {
    let ValueType::Tensor { ty, .. } = value.dtype() else {
        return Err("ONNX Runtime returned an output that is not a tensor".to_string());
    };
    let shape_of = |shape: &ort::value::Shape| -> Result<Vec<u64>, String> {
        shape.iter().map(|size| u64::try_from(*size).map_err(|_| format!("ONNX Runtime returned a size of {size}"))).collect()
    };
    let extracted = |error: ort::Error| error.to_string();
    let (shape, data) = match ty {
        TensorElementType::Float32 => {
            let (shape, data) = value.try_extract_tensor::<f32>().map_err(extracted)?;
            (shape_of(shape)?, TensorData::Float32(data.to_vec()))
        }
        TensorElementType::Float64 => {
            let (shape, data) = value.try_extract_tensor::<f64>().map_err(extracted)?;
            (shape_of(shape)?, TensorData::Float64(data.to_vec()))
        }
        TensorElementType::Int64 => {
            let (shape, data) = value.try_extract_tensor::<i64>().map_err(extracted)?;
            (shape_of(shape)?, TensorData::Int64(data.to_vec()))
        }
        TensorElementType::Int32 => {
            let (shape, data) = value.try_extract_tensor::<i32>().map_err(extracted)?;
            (shape_of(shape)?, TensorData::Int32(data.to_vec()))
        }
        TensorElementType::Bool => {
            let (shape, data) = value.try_extract_tensor::<bool>().map_err(extracted)?;
            (shape_of(shape)?, TensorData::Bool(data.to_vec()))
        }
        other => return Err(format!("ONNX Runtime returned `{other:?}` elements, which Corvid has no tensor of")),
    };
    TensorValue::new(shape, data)
}
