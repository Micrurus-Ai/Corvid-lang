//! A model file's typed signature: its inputs and outputs, each with an
//! element type and a shape whose dimensions are fixed sizes or names the
//! model leaves open.

use std::fmt;
use std::path::Path;

/// What a model file is, known from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFormat {
    Onnx,
    /// A Hugging Face `tokenizer.json`.
    Tokenizer,
    /// A GGUF language model, which prompts route to.
    Gguf,
    /// A Whisper speech-to-text model: a Hugging Face model folder.
    Whisper,
    /// A cross-encoder reranker (AI breadth B4): a Hugging Face model folder
    /// with an ONNX model and its tokenizer.
    Reranker,
    /// A sentence-transformers embedding model (embeddings E5): a Hugging
    /// Face model folder with an ONNX model, its tokenizer and its pooling.
    SentenceEncoder,
}

impl ModelFormat {
    /// The format of the file at `path`, by its extension, or `None` when
    /// it is not a model file Corvid reads.
    pub fn of(path: &Path) -> Option<Self> {
        // A folder is a Hugging Face model: a cross-encoder when its
        // `config.json` says it is a sequence classifier, else Whisper.
        if path.is_dir() {
            return Some(if crate::reranker::is_reranker_folder(path) {
                ModelFormat::Reranker
            } else if crate::sentence_encoder::is_sentence_encoder_folder(path) {
                ModelFormat::SentenceEncoder
            } else {
                ModelFormat::Whisper
            });
        }
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        if name == "tokenizer.json" || name.ends_with(".tokenizer.json") {
            return Some(ModelFormat::Tokenizer);
        }
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "onnx" => Some(ModelFormat::Onnx),
            "gguf" => Some(ModelFormat::Gguf),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ModelFormat::Onnx => "onnx",
            ModelFormat::Tokenizer => "tokenizer",
            ModelFormat::Gguf => "gguf",
            ModelFormat::Whisper => "whisper",
            ModelFormat::Reranker => "reranker",
            ModelFormat::SentenceEncoder => "sentence-encoder",
        }
    }

    /// The cargo feature that builds this format's backend.
    pub fn feature(self) -> &'static str {
        match self {
            ModelFormat::Onnx => "onnx",
            ModelFormat::Tokenizer => "tokenizer",
            ModelFormat::Gguf => "gguf",
            ModelFormat::Whisper => "whisper",
            // It runs its ONNX model through tract and its tokenizer.
            ModelFormat::Reranker | ModelFormat::SentenceEncoder => "onnx",
        }
    }
}

/// The element type of a tensor, as model files declare them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ElementType {
    Float32,
    Float64,
    Int64,
    Int32,
    Bool,
}

impl ElementType {
    /// The name Corvid source writes: `Tensor<Float32, [1, 8]>`.
    pub fn name(self) -> &'static str {
        match self {
            ElementType::Float32 => "Float32",
            ElementType::Float64 => "Float64",
            ElementType::Int64 => "Int64",
            ElementType::Int32 => "Int32",
            ElementType::Bool => "Bool",
        }
    }

    /// The element type Corvid source names `name`, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "Float32" => ElementType::Float32,
            "Float64" => ElementType::Float64,
            "Int64" => ElementType::Int64,
            "Int32" => ElementType::Int32,
            "Bool" => ElementType::Bool,
            _ => return None,
        })
    }

    pub const ALL: [ElementType; 5] =
        [ElementType::Float32, ElementType::Float64, ElementType::Int64, ElementType::Int32, ElementType::Bool];
}

/// A tensor type as Corvid source writes it: `Tensor<Float32, [batch, 8]>`.
/// The checker's type names and a model's input errors both say it this way.
pub fn tensor_type_text(element: ElementType, shape: &[Dim]) -> String {
    let dims: Vec<String> = shape.iter().map(Dim::to_string).collect();
    format!("Tensor<{}, [{}]>", element.name(), dims.join(", "))
}

/// One dimension of a shape.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dim {
    Fixed(u64),
    /// A dimension the model leaves open, by the name the file gives it
    /// (`batch`), or `?` when the file names none.
    Named(String),
}

impl fmt::Display for Dim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Dim::Fixed(n) => write!(f, "{n}"),
            Dim::Named(name) => f.write_str(name),
        }
    }
}

/// One input or output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorSpec {
    pub name: String,
    pub element: ElementType,
    pub shape: Vec<Dim>,
}

impl TensorSpec {
    /// Its type as Corvid source writes it: `Tensor<Float32, [batch, 8]>`.
    pub fn type_text(&self) -> String {
        tensor_type_text(self.element, &self.shape)
    }

    /// Whether a tensor of `element` and `shape` fits: same element type,
    /// same rank, and every fixed dimension equal.
    pub fn accepts(&self, element: ElementType, shape: &[u64]) -> bool {
        tensor_fits(self.element, &self.shape, element, shape)
    }
}

/// Whether a tensor of `element` and `shape` is a `Tensor<want, [dims]>`:
/// same element type, same rank, and every fixed dimension equal. A
/// model's inputs and a decoded tensor are both held to it.
pub fn tensor_fits(want: ElementType, dims: &[Dim], element: ElementType, shape: &[u64]) -> bool {
    element == want
        && shape.len() == dims.len()
        && dims.iter().zip(shape).all(|(dim, size)| match dim {
            Dim::Fixed(n) => n == size,
            Dim::Named(_) => true,
        })
}

/// A model's inputs and outputs, in the file's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSignature {
    pub inputs: Vec<TensorSpec>,
    pub outputs: Vec<TensorSpec>,
}
