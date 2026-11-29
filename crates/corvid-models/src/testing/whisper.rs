//! A tiny Whisper model folder written in code: a config, a word-level
//! tokenizer with Whisper's control, language and timestamp tokens, and a
//! weights file. Each field can be changed, so a test can write the folder
//! it refuses.

use std::path::Path;

#[derive(Debug, Clone)]
pub struct TinyWhisper {
    pub model_type: String,
    pub mel_bins: usize,
    /// Leave out one of Whisper's control tokens, to write a tokenizer
    /// that is not Whisper's.
    pub without_token: Option<String>,
    pub with_timestamps: bool,
}

impl Default for TinyWhisper {
    fn default() -> Self {
        TinyWhisper { model_type: "whisper".to_string(), mel_bins: 80, without_token: None, with_timestamps: true }
    }
}

impl TinyWhisper {
    /// Every token, in id order: a few words, then the control and
    /// language tokens, then the timestamps `<|0.00|>` to `<|30.00|>`.
    pub fn tokens(&self) -> Vec<String> {
        let mut tokens: Vec<String> = ["hello", "world", "corvid", "[UNK]"].iter().map(|t| t.to_string()).collect();
        for token in ["<|endoftext|>", "<|startoftranscript|>", "<|en|>", "<|fr|>", "<|translate|>", "<|transcribe|>", "<|notimestamps|>"] {
            if self.without_token.as_deref() != Some(token) {
                tokens.push(token.to_string());
            }
        }
        if self.with_timestamps {
            tokens.extend((0..=1500).map(|step| format!("<|{:.2}|>", step as f64 * 0.02)));
        }
        tokens
    }

    fn tokenizer_json(&self) -> String {
        let tokens = self.tokens();
        let vocab: serde_json::Map<String, serde_json::Value> =
            tokens.iter().enumerate().map(|(id, token)| (token.clone(), serde_json::json!(id))).collect();
        let added: Vec<serde_json::Value> = tokens
            .iter()
            .enumerate()
            .filter(|(_, token)| token.starts_with("<|"))
            .map(|(id, token)| {
                serde_json::json!({"id": id, "content": token, "single_word": false, "lstrip": false,
                    "rstrip": false, "normalized": false, "special": true})
            })
            .collect();
        serde_json::json!({
            "version": "1.0", "truncation": null, "padding": null, "added_tokens": added,
            "normalizer": null, "pre_tokenizer": {"type": "Whitespace"}, "post_processor": null, "decoder": null,
            "model": {"type": "WordLevel", "vocab": vocab, "unk_token": "[UNK]"}
        })
        .to_string()
    }

    fn config_json(&self) -> String {
        serde_json::json!({
            "model_type": self.model_type,
            "num_mel_bins": self.mel_bins,
            "max_source_positions": 1500,
            "d_model": 64,
            "encoder_attention_heads": 2,
            "encoder_layers": 1,
            "vocab_size": self.tokens().len(),
            "max_target_positions": 448,
            "decoder_attention_heads": 2,
            "decoder_layers": 1,
            "suppress_tokens": []
        })
        .to_string()
    }

    /// A safetensors file holding one tensor each for the encoder and the
    /// decoder: enough to open, not to transcribe.
    fn weights() -> Vec<u8> {
        let header = serde_json::json!({
            "model.encoder.conv1.bias": {"dtype": "F32", "shape": [1], "data_offsets": [0, 4]},
            "model.decoder.layer_norm.bias": {"dtype": "F32", "shape": [1], "data_offsets": [4, 8]}
        })
        .to_string();
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(&[0u8; 8]);
        bytes
    }

    /// Write the folder's three files into `folder`.
    pub fn write(&self, folder: &Path) {
        std::fs::create_dir_all(folder).expect("the model folder");
        std::fs::write(folder.join("config.json"), self.config_json()).expect("config.json");
        std::fs::write(folder.join("tokenizer.json"), self.tokenizer_json()).expect("tokenizer.json");
        std::fs::write(folder.join("model.safetensors"), Self::weights()).expect("model.safetensors");
    }
}
