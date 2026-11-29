//! A tiny GGUF file written in code: a byte-level BPE vocabulary (the 256
//! byte tokens, a few merges, and three control tokens), a chat template,
//! and the metadata a language model declares. Each field can be changed,
//! so a test can write the file it refuses.

use candle_core::quantized::gguf_file::{self, Value};
use candle_core::quantized::{GgmlDType, QTensor};
use candle_core::{Device, Tensor};

/// What [`TinyGguf::write`] puts in the file.
#[derive(Debug, Clone)]
pub struct TinyGguf {
    pub architecture: String,
    pub context_length: u32,
    pub tokenizer_model: String,
    pub pre: String,
    pub chat_template: Option<String>,
    pub add_bos: bool,
    /// Seeds the random weights, so a different seed is a different model.
    pub weights_seed: u64,
    /// With `tokenizer_model: "llama"`, give every SentencePiece piece the
    /// same score, as some conversions write them.
    pub equal_scores: bool,
}

/// A template in Qwen's shape: each message between `<|im_start|>` and
/// `<|im_end|>`, then the assistant's turn opened for the answer.
pub const TINY_CHAT_TEMPLATE: &str = "{% for message in messages %}<|im_start|>{{ message.role }}\n{{ message.content.strip() }}<|im_end|>\n{% endfor %}{% if add_generation_prompt %}<|im_start|>assistant\n{% endif %}";

/// The merges, in rank order: `he`, `hel`, `hell`, `hello`, `Ġhello`
/// (a space then `hello`), `12` and `123`.
const MERGES: [&str; 7] = ["h e", "he l", "hel l", "hell o", "Ġ hello", "1 2", "12 3"];

/// The control tokens, after the 256 byte tokens and the merged ones.
pub const CONTROL_TOKENS: [&str; 3] = ["<|endoftext|>", "<|im_start|>", "<|im_end|>"];

impl Default for TinyGguf {
    fn default() -> Self {
        TinyGguf {
            architecture: "qwen2".to_string(),
            context_length: 64,
            tokenizer_model: "gpt2".to_string(),
            pre: "qwen2".to_string(),
            chat_template: Some(TINY_CHAT_TEMPLATE.to_string()),
            add_bos: false,
            weights_seed: 1,
            equal_scores: false,
        }
    }
}

/// The byte-level alphabet: each byte as the character GPT-2's BPE
/// writes it, in byte order.
fn byte_tokens() -> Vec<String> {
    let mut printable: Vec<u32> = (u32::from(b'!')..=u32::from(b'~')).collect();
    printable.extend(0xA1..=0xAC);
    printable.extend(0xAE..=0xFF);
    let mut shifted = 0;
    (0u32..256)
        .map(|byte| {
            let code = if printable.contains(&byte) {
                byte
            } else {
                shifted += 1;
                255 + shifted
            };
            char::from_u32(code).expect("a byte-level character").to_string()
        })
        .collect()
}

/// A SentencePiece vocabulary: `<unk>`, `<s>`, `</s>`, the 256 byte
/// pieces `<0x00>` to `<0xFF>`, then pieces that build `▁hello`, each
/// scored by how early it merges.
pub const SENTENCEPIECE_PIECES: [&str; 10] = ["▁", "h", "e", "l", "o", "he", "hel", "hell", "hello", "▁hello"];

impl TinyGguf {
    /// Every SentencePiece token, in id order.
    pub fn sentencepiece_tokens() -> Vec<String> {
        let mut tokens: Vec<String> = ["<unk>", "<s>", "</s>"].iter().map(|t| t.to_string()).collect();
        tokens.extend((0..=255u8).map(|byte| format!("<0x{}>", corvid_hex::encode(&[byte]).to_uppercase())));
        tokens.extend(SENTENCEPIECE_PIECES.iter().map(|t| t.to_string()));
        tokens
    }

    /// The id of SentencePiece `token`.
    pub fn sentencepiece_id(token: &str) -> u32 {
        Self::sentencepiece_tokens().iter().position(|t| t == token).expect("a token of the tiny vocabulary") as u32
    }

    /// Every token, in id order: the bytes, the merged tokens, the control
    /// tokens.
    pub fn tokens() -> Vec<String> {
        let mut tokens = byte_tokens();
        for merge in MERGES {
            tokens.push(merge.replace(' ', ""));
        }
        tokens.extend(CONTROL_TOKENS.iter().map(|token| token.to_string()));
        tokens
    }

    /// The id of `token`.
    pub fn id(token: &str) -> u32 {
        Self::tokens().iter().position(|t| t == token).expect("a token of the tiny vocabulary") as u32
    }

    pub fn write(&self) -> Vec<u8> {
        if self.tokenizer_model == "llama" {
            return self.write_sentencepiece();
        }
        let tokens = Self::tokens();
        let control = tokens.len() - CONTROL_TOKENS.len();
        let token_type: Vec<Value> =
            (0..tokens.len()).map(|id| Value::I32(if id >= control { 3 } else { 1 })).collect();
        let arch = &self.architecture;
        let mut metadata: Vec<(String, Value)> = vec![
            ("general.architecture".into(), Value::String(arch.clone())),
            (format!("{arch}.context_length"), Value::U32(self.context_length)),
            ("tokenizer.ggml.model".into(), Value::String(self.tokenizer_model.clone())),
            ("tokenizer.ggml.pre".into(), Value::String(self.pre.clone())),
            ("tokenizer.ggml.tokens".into(), Value::Array(tokens.iter().cloned().map(Value::String).collect())),
            ("tokenizer.ggml.token_type".into(), Value::Array(token_type)),
            ("tokenizer.ggml.merges".into(), Value::Array(MERGES.iter().map(|m| Value::String(m.to_string())).collect())),
            ("tokenizer.ggml.eos_token_id".into(), Value::U32(Self::id("<|im_end|>"))),
            ("tokenizer.ggml.bos_token_id".into(), Value::U32(Self::id("<|endoftext|>"))),
            ("tokenizer.ggml.add_bos_token".into(), Value::Bool(self.add_bos)),
        ];
        if let Some(template) = &self.chat_template {
            metadata.push(("tokenizer.chat_template".into(), Value::String(template.clone())));
        }
        let tensors = self.weights(tokens.len(), &mut metadata);
        let entries: Vec<(&str, &Value)> = metadata.iter().map(|(key, value)| (key.as_str(), value)).collect();
        let tensor_entries: Vec<(&str, &QTensor)> = tensors.iter().map(|(name, tensor)| (name.as_str(), tensor)).collect();
        let mut bytes = std::io::Cursor::new(Vec::new());
        gguf_file::write(&mut bytes, &entries, &tensor_entries).expect("the tiny GGUF file is written");
        bytes.into_inner()
    }

    /// The file with a SentencePiece tokenizer (`tokenizer.ggml.model =
    /// "llama"`), as Llama 2, Mistral and Gemma files have.
    fn write_sentencepiece(&self) -> Vec<u8> {
        let tokens = Self::sentencepiece_tokens();
        // unknown 2, control 3, byte 6, normal 1, as GGUF numbers them.
        let token_type: Vec<Value> = (0..tokens.len())
            .map(|id| Value::I32(match id { 0 => 2, 1 | 2 => 3, 3..=258 => 6, _ => 1 }))
            .collect();
        let scores: Vec<Value> = (0..tokens.len())
            .map(|id| Value::F32(if self.equal_scores || id < 259 { 0.0 } else { -(id as f32 - 258.0) }))
            .collect();
        let arch = &self.architecture;
        let mut metadata: Vec<(String, Value)> = vec![
            ("general.architecture".into(), Value::String(arch.clone())),
            (format!("{arch}.context_length"), Value::U32(self.context_length)),
            ("tokenizer.ggml.model".into(), Value::String("llama".into())),
            ("tokenizer.ggml.tokens".into(), Value::Array(tokens.iter().cloned().map(Value::String).collect())),
            ("tokenizer.ggml.token_type".into(), Value::Array(token_type)),
            ("tokenizer.ggml.scores".into(), Value::Array(scores)),
            ("tokenizer.ggml.unknown_token_id".into(), Value::U32(0)),
            ("tokenizer.ggml.bos_token_id".into(), Value::U32(1)),
            ("tokenizer.ggml.eos_token_id".into(), Value::U32(2)),
            ("tokenizer.ggml.add_bos_token".into(), Value::Bool(self.add_bos)),
        ];
        let tensors = self.weights(tokens.len(), &mut metadata);
        let entries: Vec<(&str, &Value)> = metadata.iter().map(|(key, value)| (key.as_str(), value)).collect();
        let tensor_entries: Vec<(&str, &QTensor)> = tensors.iter().map(|(name, tensor)| (name.as_str(), tensor)).collect();
        let mut bytes = std::io::Cursor::new(Vec::new());
        gguf_file::write(&mut bytes, &entries, &tensor_entries).expect("the tiny GGUF file is written");
        bytes.into_inner()
    }
}

/// The tiny model's sizes: one layer, 64 wide, two query heads of 32
/// sharing one key and value head. 32 is the smallest head Metal's
/// attention kernel takes.
const EMBEDDING: usize = 64;
const HEADS: usize = 2;
const KV_HEADS: usize = 1;
const HEAD_DIM: usize = EMBEDDING / HEADS;
const FEED_FORWARD: usize = 128;

impl TinyGguf {
    /// Random weights in the layout of the file's architecture, with the
    /// metadata its loader reads. A family Corvid does not run gets none.
    fn weights(&self, vocab: usize, metadata: &mut Vec<(String, Value)>) -> Vec<(String, QTensor)> {
        let arch = self.architecture.as_str();
        if !["llama", "qwen2", "qwen3"].contains(&arch) {
            return Vec::new();
        }
        let count = |n: usize| Value::U32(n as u32);
        metadata.extend([
            (format!("{arch}.attention.head_count"), count(HEADS)),
            (format!("{arch}.attention.head_count_kv"), count(KV_HEADS)),
            (format!("{arch}.embedding_length"), count(EMBEDDING)),
            (format!("{arch}.block_count"), count(1)),
            (format!("{arch}.feed_forward_length"), count(FEED_FORWARD)),
            (format!("{arch}.attention.layer_norm_rms_epsilon"), Value::F32(1e-6)),
            (format!("{arch}.rope.freq_base"), Value::F32(10000.0)),
            (format!("{arch}.rope.dimension_count"), count(HEAD_DIM)),
            (format!("{arch}.attention.key_length"), count(HEAD_DIM)),
        ]);
        let mut state = self.weights_seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut tensor = |name: &str, dims: &[usize], ones: bool| {
            let len: usize = dims.iter().product();
            let values: Vec<f32> = (0..len)
                .map(|_| {
                    if ones {
                        return 1.0;
                    }
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    ((state >> 40) as f32 / (1u64 << 24) as f32) - 0.5
                })
                .collect();
            let tensor = Tensor::from_vec(values, dims, &Device::Cpu).expect("a weight tensor");
            (name.to_string(), QTensor::quantize(&tensor, GgmlDType::F32).expect("an f32 weight"))
        };
        let kv = KV_HEADS * HEAD_DIM;
        let mut tensors = vec![
            tensor("token_embd.weight", &[vocab, EMBEDDING], false),
            tensor("output_norm.weight", &[EMBEDDING], true),
            tensor("output.weight", &[vocab, EMBEDDING], false),
            tensor("blk.0.attn_norm.weight", &[EMBEDDING], true),
            tensor("blk.0.ffn_norm.weight", &[EMBEDDING], true),
            tensor("blk.0.attn_q.weight", &[EMBEDDING, EMBEDDING], false),
            tensor("blk.0.attn_k.weight", &[kv, EMBEDDING], false),
            tensor("blk.0.attn_v.weight", &[kv, EMBEDDING], false),
            tensor("blk.0.attn_output.weight", &[EMBEDDING, EMBEDDING], false),
            tensor("blk.0.ffn_gate.weight", &[FEED_FORWARD, EMBEDDING], false),
            tensor("blk.0.ffn_up.weight", &[FEED_FORWARD, EMBEDDING], false),
            tensor("blk.0.ffn_down.weight", &[EMBEDDING, FEED_FORWARD], false),
        ];
        if arch == "qwen2" {
            tensors.push(tensor("blk.0.attn_q.bias", &[EMBEDDING], false));
            tensors.push(tensor("blk.0.attn_k.bias", &[kv], false));
            tensors.push(tensor("blk.0.attn_v.bias", &[kv], false));
        }
        if arch == "qwen3" {
            tensors.push(tensor("blk.0.attn_q_norm.weight", &[HEAD_DIM], true));
            tensors.push(tensor("blk.0.attn_k_norm.weight", &[HEAD_DIM], true));
        }
        tensors
    }
}
