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
    /// A multilingual model, which detects the language it hears: its
    /// vocabulary is Whisper's full size.
    pub multilingual: bool,
    /// Seeds the random weights, so a different seed is a different model.
    pub weights_seed: u64,
}

impl Default for TinyWhisper {
    fn default() -> Self {
        TinyWhisper {
            model_type: "whisper".to_string(),
            mel_bins: 80,
            without_token: None,
            with_timestamps: true,
            multilingual: false,
            weights_seed: 1,
        }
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
            "vocab_size": if self.multilingual { 51865 } else { self.tokens().len() },
            "max_target_positions": 448,
            "decoder_attention_heads": 2,
            "decoder_layers": 1,
            "suppress_tokens": []
        })
        .to_string()
    }

    /// Random weights for every tensor candle's Whisper reads, named by
    /// candle's own loader, each value from a seeded generator, so the same
    /// seed is the same model.
    fn write_weights(&self, path: &Path) {
        use candle_core::{DType, Device, Tensor};
        let varmap = candle_nn::VarMap::new();
        let builder = candle_nn::VarBuilder::from_varmap(&varmap, DType::F32, &Device::Cpu);
        let config: candle_transformers::models::whisper::Config =
            serde_json::from_str(&self.config_json()).expect("the tiny config");
        candle_transformers::models::whisper::model::Whisper::load(&builder, config).expect("the tiny model's tensors");
        let mut state = self.weights_seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let data = varmap.data().lock().expect("the weights");
        let mut names: Vec<&String> = data.keys().collect();
        names.sort();
        for name in names {
            let var = &data[name];
            let values: Vec<f32> = (0..var.elem_count())
                .map(|_| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    (((state >> 40) as f32 / (1u64 << 24) as f32) - 0.5) * 0.2
                })
                .collect();
            let tensor = Tensor::from_vec(values, var.shape(), &Device::Cpu).expect("a weight");
            var.set(&tensor).expect("a weight of its shape");
        }
        drop(data);
        varmap.save(path).expect("model.safetensors");
    }

    /// Write the folder's three files into `folder`.
    pub fn write(&self, folder: &Path) {
        std::fs::create_dir_all(folder).expect("the model folder");
        std::fs::write(folder.join("config.json"), self.config_json()).expect("config.json");
        std::fs::write(folder.join("tokenizer.json"), self.tokenizer_json()).expect("tokenizer.json");
        self.write_weights(&folder.join("model.safetensors"));
    }
}
