//! A tiny sentence-transformers folder written in code (embeddings E5):
//! `modules.json`, `config.json`, `tokenizer.json`, `1_Pooling/config.json`
//! and `onnx/model.onnx`. Its model gives each token a fixed two-number
//! vector, so a test knows the pooled, normalized vector to expect, and the
//! real path (tokenizing, the batch, pooling under the mask, normalizing) is
//! what runs.

use super::reranker::{tokenizer, WORDS};
use crate::onnx_proto as pb;
use prost::Message;
use std::path::Path;

/// Each word's vector, by its id in [`WORDS`]: `river` points one way,
/// `sea` another, and every other word, `[CLS]` and `[SEP]` included,
/// is zero.
pub fn word_vector(word: &str) -> [f32; 2] {
    match word {
        "river" => [1.0, 0.0],
        "north" => [1.0, 1.0],
        "sea" => [0.0, 1.0],
        "road" => [-1.0, 0.0],
        "hills" => [-1.0, -1.0],
        _ => [0.0, 0.0],
    }
}

#[derive(Debug, Clone)]
pub struct TinySentenceEncoder {
    /// `pooling_mode_mean_tokens`, or else `pooling_mode_cls_token`.
    pub mean: bool,
    /// Whether `modules.json` lists a `Normalize` module.
    pub normalize: bool,
    /// The most tokens a text may be.
    pub max_seq_length: usize,
    /// A pooling mode Corvid does not read, set to true when named.
    pub other_pooling: Option<&'static str>,
    /// A word whose vector is infinite, so a text holding it embeds to a
    /// vector that is not finite, as a broken model's would.
    pub infinite_word: Option<&'static str>,
}

impl Default for TinySentenceEncoder {
    fn default() -> Self {
        Self { mean: true, normalize: true, max_seq_length: 16, other_pooling: None, infinite_word: None }
    }
}

impl TinySentenceEncoder {
    pub fn write(&self, folder: &Path) {
        std::fs::create_dir_all(folder.join("onnx")).unwrap();
        std::fs::create_dir_all(folder.join("1_Pooling")).unwrap();
        let mut modules = vec![
            serde_json::json!({ "idx": 0, "name": "0", "path": "", "type": "sentence_transformers.models.Transformer" }),
            serde_json::json!({ "idx": 1, "name": "1", "path": "1_Pooling", "type": "sentence_transformers.models.Pooling" }),
        ];
        if self.normalize {
            modules.push(serde_json::json!({ "idx": 2, "name": "2", "path": "2_Normalize", "type": "sentence_transformers.models.Normalize" }));
        }
        std::fs::write(folder.join("modules.json"), serde_json::to_string_pretty(&modules).unwrap()).unwrap();
        let mut pooling = serde_json::json!({
            "word_embedding_dimension": 2,
            "pooling_mode_cls_token": !self.mean,
            "pooling_mode_mean_tokens": self.mean,
        });
        if let Some(other) = self.other_pooling {
            pooling[other] = serde_json::json!(true);
        }
        std::fs::write(folder.join("1_Pooling/config.json"), pooling.to_string()).unwrap();
        std::fs::write(folder.join("config.json"), serde_json::json!({ "architectures": ["BertModel"], "model_type": "bert", "max_position_embeddings": 512 }).to_string()).unwrap();
        std::fs::write(folder.join("sentence_bert_config.json"), serde_json::json!({ "max_seq_length": self.max_seq_length }).to_string()).unwrap();
        std::fs::write(folder.join("tokenizer.json"), tokenizer()).unwrap();
        std::fs::write(folder.join("onnx/model.onnx"), model(self.infinite_word)).unwrap();
    }
}

fn int64_input(name: &str) -> pb::ValueInfoProto {
    use pb::tensor_shape_proto::{dimension::Value, Dimension};
    let dim = |param: &str| Dimension { value: Some(Value::DimParam(param.to_string())), ..Default::default() };
    pb::ValueInfoProto {
        name: name.to_string(),
        r#type: Some(pb::TypeProto {
            value: Some(pb::type_proto::Value::TensorType(pb::type_proto::Tensor {
                elem_type: 7,
                shape: Some(pb::TensorShapeProto { dim: vec![dim("batch"), dim("sequence")] }),
            })),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn hidden_output() -> pb::ValueInfoProto {
    use pb::tensor_shape_proto::{dimension::Value, Dimension};
    let param = |name: &str| Dimension { value: Some(Value::DimParam(name.to_string())), ..Default::default() };
    pb::ValueInfoProto {
        name: "last_hidden_state".to_string(),
        r#type: Some(pb::TypeProto {
            value: Some(pb::type_proto::Value::TensorType(pb::type_proto::Tensor {
                elem_type: 1,
                shape: Some(pb::TensorShapeProto {
                    dim: vec![param("batch"), param("sequence"), Dimension { value: Some(Value::DimValue(2)), ..Default::default() }],
                }),
            })),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `last_hidden_state[b, s] = vectors[input_ids[b, s]]`; the mask is an
/// input, as a real model's is, and pooling reads it.
fn model(infinite_word: Option<&str>) -> Vec<u8> {
    let vectors = pb::TensorProto {
        name: "vectors".to_string(),
        dims: vec![WORDS.len() as i64, 2],
        data_type: 1,
        float_data: WORDS.iter().flat_map(|(word, _)| if Some(*word) == infinite_word { [f32::INFINITY, 0.0] } else { word_vector(word) }).collect(),
        ..Default::default()
    };
    let graph = pb::GraphProto {
        name: "tiny_sentence_encoder".to_string(),
        node: vec![pb::NodeProto {
            op_type: "Gather".to_string(),
            input: vec!["vectors".to_string(), "input_ids".to_string()],
            output: vec!["last_hidden_state".to_string()],
            ..Default::default()
        }],
        initializer: vec![vectors],
        input: vec![int64_input("input_ids"), int64_input("attention_mask"), int64_input("token_type_ids")],
        output: vec![hidden_output()],
        ..Default::default()
    };
    pb::ModelProto {
        ir_version: 7,
        opset_import: vec![pb::OperatorSetIdProto { domain: String::new(), version: 13 }],
        graph: Some(graph),
        ..Default::default()
    }
    .encode_to_vec()
}
