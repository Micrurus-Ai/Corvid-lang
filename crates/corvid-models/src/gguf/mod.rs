//! A GGUF language model (B51 N3), opened for a program: everything a
//! prompt needs comes from the one file its hash pins, the architecture,
//! context length, tokenizer and chat template, so no second file can
//! disagree with the model. The weights are read only when the model first
//! generates; a replayed run never reads them.

#[cfg(feature = "gguf")]
mod generate;
#[cfg(feature = "llama-cpp")]
mod llama_cpp;
#[cfg(feature = "gguf")]
mod metadata;
#[cfg(feature = "gguf")]
mod template;
#[cfg(feature = "gguf")]
mod vocab;

use crate::error::ModelError;
use crate::identity::ModelIdentity;
use crate::signature::ModelFormat;
use std::path::{Path, PathBuf};

#[cfg(feature = "gguf")]
pub use generate::{GenerationSettings, Generated, StopReason};

/// The model families N3 runs, by the file's `general.architecture`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Architecture {
    /// Llama 2 and 3, Mistral, and the other files llama.cpp writes as `llama`.
    Llama,
    Qwen2,
    Qwen3,
}

impl Architecture {
    pub const ALL: [Architecture; 3] = [Architecture::Llama, Architecture::Qwen2, Architecture::Qwen3];

    /// The name a GGUF file gives it.
    pub fn name(self) -> &'static str {
        match self {
            Architecture::Llama => "llama",
            Architecture::Qwen2 => "qwen2",
            Architecture::Qwen3 => "qwen3",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|architecture| architecture.name() == name)
    }
}

/// What a GGUF file says about the model, read when the program is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageModelInfo {
    pub architecture: Architecture,
    /// The most tokens the model attends to, prompt and answer together.
    pub context_length: u64,
    /// The tokens that end an answer.
    pub end_tokens: Vec<u32>,
}

#[derive(Debug)]
pub struct GgufFile {
    identity: ModelIdentity,
    path: PathBuf,
    info: LanguageModelInfo,
    #[cfg(feature = "gguf")]
    vocab: vocab::Vocab,
    #[cfg(feature = "gguf")]
    template: Option<template::ChatTemplate>,
    /// Read on the first answer; a replayed run never reads them.
    #[cfg(feature = "gguf")]
    weights: std::sync::Mutex<Option<generate::Loaded>>,
    /// The tokenizer as a token trie, built for the first constrained answer.
    #[cfg(feature = "gguf")]
    token_env: TokenTrie,
    /// The engine that runs the forward pass, `corvid.toml`'s choice.
    engine: GgufEngine,
}

/// The engine that runs a GGUF model's forward pass (Native model
/// inference N5). Tokenizing, the chat template, sampling and the
/// constraint are Corvid's on both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GgufEngine {
    /// candle, pure Rust, which every corvid with local models has.
    Candle,
    /// llama.cpp, in a corvid built with `--features llama-cpp`.
    LlamaCpp,
}

impl GgufEngine {
    /// The name `corvid.toml` and a trace use for it.
    pub fn name(self) -> &'static str {
        match self {
            GgufEngine::Candle => "candle",
            GgufEngine::LlamaCpp => "llama-cpp",
        }
    }
}

impl GgufFile {
    /// The model, its forward pass run by llama.cpp. A corvid built
    /// without the `llama-cpp` feature refuses it by name, and never runs
    /// the model another way.
    pub fn on_llama_cpp(mut self) -> Result<Self, ModelError> {
        if !cfg!(feature = "llama-cpp") {
            return Err(ModelError::BackendNotBuilt { path: self.identity.path.clone(), format: "llama.cpp", feature: "llama-cpp" });
        }
        self.engine = GgufEngine::LlamaCpp;
        Ok(self)
    }

    /// The engine that runs the model.
    pub fn engine(&self) -> GgufEngine {
        self.engine
    }

    /// The engine as a trace names it, `None` for the built-in one.
    pub fn backend_label(&self) -> Option<String> {
        (self.engine == GgufEngine::LlamaCpp).then(|| "llama-cpp".to_string())
    }
}

impl GgufFile {
    /// Open the GGUF file at `path`, named `named` in the program. Its
    /// SHA-256 is computed as it is read, a piece at a time, so a file of
    /// several gigabytes is never held in memory.
    pub fn open(path: &Path, named: &str) -> Result<Self, ModelError> {
        if ModelFormat::of(path) != Some(ModelFormat::Gguf) {
            return Err(ModelError::WrongKind { path: named.to_string(), reason: "a language model is a `.gguf` file".to_string() });
        }
        let sha256 = crate::identity::sha256_of_file(path)
            .map_err(|error| ModelError::Unreadable { path: named.to_string(), reason: error.to_string() })?;
        let identity = ModelIdentity { path: named.to_string(), format: ModelFormat::Gguf, sha256 };
        Self::read(path, identity)
    }

    #[cfg(feature = "gguf")]
    fn read(path: &Path, identity: ModelIdentity) -> Result<Self, ModelError> {
        let invalid = |reason: String| ModelError::Invalid { path: identity.path.clone(), reason };
        let mut file = std::fs::File::open(path)
            .map_err(|error| ModelError::Unreadable { path: identity.path.clone(), reason: error.to_string() })?;
        let content = candle_core::quantized::gguf_file::Content::read(&mut file)
            .map_err(|error| invalid(format!("it is not a GGUF file: {error}")))?;
        let read = metadata::Metadata::new(&content.metadata);
        let info = read.language_model_info().map_err(invalid)?;
        let vocab = vocab::Vocab::from_metadata(&read).map_err(invalid)?;
        let template = read
            .optional_string("tokenizer.chat_template")
            .map_err(invalid)?
            .map(|source| template::ChatTemplate::new(source, &vocab))
            .transpose()
            .map_err(invalid)?;
        Ok(GgufFile {
            identity,
            path: path.to_path_buf(),
            info,
            vocab,
            template,
            weights: std::sync::Mutex::new(None),
            token_env: TokenTrie::default(),
            engine: GgufEngine::Candle,
        })
    }

    // Refused by name: the backend was not built into this corvid.
    #[cfg(not(feature = "gguf"))]
    fn read(_path: &Path, identity: ModelIdentity) -> Result<Self, ModelError> {
        Err(ModelError::BackendNotBuilt {
            path: identity.path,
            format: ModelFormat::Gguf.name(),
            feature: ModelFormat::Gguf.feature(),
        })
    }

    pub fn identity(&self) -> &ModelIdentity {
        &self.identity
    }

    pub fn info(&self) -> &LanguageModelInfo {
        &self.info
    }

    /// Where the file is, for reading its weights when it first generates.
    /// How many tokens the file's vocabulary holds.
    #[cfg(feature = "llama-cpp")]
    pub(crate) fn vocabulary_size(&self) -> usize {
        self.vocab.size()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `prompt` as the model is given it: inside the file's chat template
    /// as one user message, or as it is when the file has none.
    #[cfg(feature = "gguf")]
    pub fn prompt_text(&self, prompt: &str) -> Result<String, ModelError> {
        match &self.template {
            Some(template) => template.render_user(prompt).map_err(|reason| self.failed(reason)),
            None => Ok(prompt.to_string()),
        }
    }

    /// A conversation as the model is given it, each message `(role,
    /// content)`, inside the file's chat template. A file without one takes
    /// a single message only, as it is.
    #[cfg(feature = "gguf")]
    pub fn conversation_text(&self, messages: &[(&str, &str)]) -> Result<String, ModelError> {
        match (&self.template, messages) {
            (Some(template), _) => template.render(messages).map_err(|reason| self.failed(reason)),
            (None, [(_, content)]) => Ok(content.to_string()),
            (None, _) => Err(self.failed(
                "the file has no chat template, so it takes one prompt, not a conversation".to_string(),
            )),
        }
    }

    /// The token ids of `text`, its special tokens recognized, with the
    /// file's beginning-of-sequence token when it asks for one.
    #[cfg(feature = "gguf")]
    pub fn encode(&self, text: &str) -> Result<Vec<u32>, ModelError> {
        self.vocab.encode(text).map_err(|reason| self.failed(reason))
    }

    /// The text `ids` stand for, special tokens left out.
    #[cfg(feature = "gguf")]
    pub fn decode(&self, ids: &[u32]) -> Result<String, ModelError> {
        self.vocab.decode(ids).map_err(|reason| self.failed(reason))
    }

    #[cfg(feature = "gguf")]
    fn failed(&self, reason: String) -> ModelError {
        ModelError::RunFailed { path: self.identity.path.clone(), reason }
    }
}

#[cfg(feature = "gguf")]
impl GgufFile {
    /// Whether the weights have been read, which a replayed run never does.
    pub fn weights_read(&self) -> bool {
        self.weights.lock().map(|weights| weights.is_some()).unwrap_or(true)
    }
}

impl GgufFile {
    /// How many tokens `prompt` is once the file's chat template holds it,
    /// for checking, before anything runs, that a prompt fits the context.
    pub fn prompt_token_count(&self, prompt: &str) -> Result<u64, ModelError> {
        #[cfg(feature = "gguf")]
        {
            let text = self.prompt_text(prompt)?;
            Ok(self.encode(&text)?.len() as u64)
        }
        #[cfg(not(feature = "gguf"))]
        {
            let _ = prompt;
            unreachable!("a GGUF file cannot be opened without its backend")
        }
    }
}

#[cfg(feature = "gguf")]
impl GgufFile {
    /// The file's tokenizer as the token trie a constraint masks over, built
    /// once, with the model's ending tokens as its ends.
    fn token_env(&self) -> Result<toktrie::TokEnv, String> {
        if let Some(env) = self.token_env.0.get() {
            return Ok(env.clone());
        }
        let mut bytes = toktrie_hf_tokenizers::ByteTokenizer::from_tokenizer(self.vocab.tokenizer().clone())
            .map_err(|error| format!("its tokenizer cannot constrain generation: {error}"))?;
        bytes.set_eos_tokens(&self.info.end_tokens);
        let env = bytes.into_tok_env(None).map_err(|error| format!("its tokenizer cannot constrain generation: {error}"))?;
        Ok(self.token_env.0.get_or_init(|| env).clone())
    }
}

/// The token trie, built once; a trie has no useful debug form.
#[cfg(feature = "gguf")]
#[derive(Default)]
struct TokenTrie(std::sync::OnceLock<toktrie::TokEnv>);

#[cfg(feature = "gguf")]
impl std::fmt::Debug for TokenTrie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.get().is_some() { "TokenTrie(built)" } else { "TokenTrie(not built)" })
    }
}
