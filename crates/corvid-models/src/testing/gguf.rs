//! A tiny GGUF file written in code: a byte-level BPE vocabulary (the 256
//! byte tokens, a few merges, and three control tokens), a chat template,
//! and the metadata a language model declares. Each field can be changed,
//! so a test can write the file it refuses.

use candle_core::quantized::gguf_file::{self, Value};

/// What [`TinyGguf::write`] puts in the file.
#[derive(Debug, Clone)]
pub struct TinyGguf {
    pub architecture: String,
    pub context_length: u32,
    pub tokenizer_model: String,
    pub pre: String,
    pub chat_template: Option<String>,
    pub add_bos: bool,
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

impl TinyGguf {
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
        let entries: Vec<(&str, &Value)> = metadata.iter().map(|(key, value)| (key.as_str(), value)).collect();
        let mut bytes = std::io::Cursor::new(Vec::new());
        gguf_file::write(&mut bytes, &entries, &[]).expect("the tiny GGUF file is written");
        bytes.into_inner()
    }
}
