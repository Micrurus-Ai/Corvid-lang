//! A tiny cross-encoder folder written in code (AI breadth B4): the
//! `config.json`, `tokenizer.json` and `onnx/model.onnx` a
//! sentence-transformers export holds. Its "model" scores a pair by the sum
//! of fixed weights of the passage's words: the words in segment 1, with
//! the query's words in segment 0 counting for nothing. So a test checks
//! the real path, pair tokenization with separators, segment ids, padding
//! and the attention mask, and knows the ranking to expect.

use crate::onnx_proto as pb;
use prost::Message;
use std::path::Path;

/// The vocabulary, in id order, and each word's weight as a passage word.
pub const WORDS: [(&str, f32); 18] = [
    ("[PAD]", 0.0),
    ("[UNK]", 0.0),
    ("[CLS]", 0.0),
    ("[SEP]", 0.0),
    ("the", 0.0),
    ("river", 5.0),
    ("runs", 0.5),
    ("north", 3.0),
    ("to", 0.0),
    ("sea", 2.0),
    ("road", 0.5),
    ("climbs", 0.25),
    ("east", 0.25),
    ("into", 0.0),
    ("hills", 0.125),
    ("where", 0.0),
    ("does", 0.0),
    ("go", 0.0),
];

#[derive(Debug, Clone)]
pub struct TinyCrossEncoder {
    /// The labels `config.json` names: one for a reranker.
    pub labels: usize,
    /// The model's length, which a passage is cut to.
    pub max_length: usize,
    /// A word whose weight is infinite, so a passage holding it scores
    /// a number that is not finite, as a broken model's would.
    pub infinite_word: Option<&'static str>,
}

impl Default for TinyCrossEncoder {
    fn default() -> Self {
        Self { labels: 1, max_length: 64, infinite_word: None }
    }
}

impl TinyCrossEncoder {
    pub fn write(&self, folder: &Path) {
        std::fs::create_dir_all(folder.join("onnx")).unwrap();
        let id2label: serde_json::Map<String, serde_json::Value> =
            (0..self.labels).map(|label| (label.to_string(), serde_json::json!(format!("LABEL_{label}")))).collect();
        let config = serde_json::json!({
            "architectures": ["BertForSequenceClassification"],
            "model_type": "bert",
            "id2label": id2label,
            "max_position_embeddings": self.max_length,
        });
        std::fs::write(folder.join("config.json"), serde_json::to_string_pretty(&config).unwrap()).unwrap();
        std::fs::write(folder.join("tokenizer.json"), tokenizer()).unwrap();
        std::fs::write(folder.join("onnx/model.onnx"), model(self.infinite_word)).unwrap();
    }
}

/// The word-level tokenizer both tiny text models use: [`WORDS`] in id
/// order, with `[CLS] A [SEP]` for one text and `[CLS] A [SEP] B [SEP]`
/// for a pair.
pub(super) fn tokenizer() -> String {
    let vocab: serde_json::Map<String, serde_json::Value> =
        WORDS.iter().enumerate().map(|(id, (word, _))| (word.to_string(), serde_json::json!(id))).collect();
    let special = |token: &str, type_id: u32| serde_json::json!({ "SpecialToken": { "id": token, "type_id": type_id } });
    let sequence = |id: &str, type_id: u32| serde_json::json!({ "Sequence": { "id": id, "type_id": type_id } });
    serde_json::json!({
        "version": "1.0", "truncation": null, "padding": null, "added_tokens": [],
        "normalizer": { "type": "Lowercase" },
        "pre_tokenizer": { "type": "Whitespace" },
        "post_processor": {
            "type": "TemplateProcessing",
            "single": [special("[CLS]", 0), sequence("A", 0), special("[SEP]", 0)],
            "pair": [special("[CLS]", 0), sequence("A", 0), special("[SEP]", 0), sequence("B", 1), special("[SEP]", 1)],
            "special_tokens": {
                "[CLS]": { "id": "[CLS]", "ids": [2], "tokens": ["[CLS]"] },
                "[SEP]": { "id": "[SEP]", "ids": [3], "tokens": ["[SEP]"] }
            }
        },
        "decoder": null,
        "model": { "type": "WordLevel", "vocab": vocab, "unk_token": "[UNK]" }
    })
    .to_string()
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

fn scores_output() -> pb::ValueInfoProto {
    use pb::tensor_shape_proto::{dimension::Value, Dimension};
    pb::ValueInfoProto {
        name: "logits".to_string(),
        r#type: Some(pb::TypeProto {
            value: Some(pb::type_proto::Value::TensorType(pb::type_proto::Tensor {
                elem_type: 1,
                shape: Some(pb::TensorShapeProto {
                    dim: vec![
                        Dimension { value: Some(Value::DimParam("batch".to_string())), ..Default::default() },
                        Dimension { value: Some(Value::DimValue(1)), ..Default::default() },
                    ],
                }),
            })),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn node(op: &str, inputs: &[&str], output: &str, attributes: Vec<pb::AttributeProto>) -> pb::NodeProto {
    pb::NodeProto {
        op_type: op.to_string(),
        input: inputs.iter().map(|s| s.to_string()).collect(),
        output: vec![output.to_string()],
        attribute: attributes,
        ..Default::default()
    }
}

fn int_attribute(name: &str, value: i64) -> pb::AttributeProto {
    pb::AttributeProto { name: name.to_string(), i: value, r#type: pb::attribute_proto::AttributeType::Int as i32, ..Default::default() }
}

/// `logits[b, 0] = Σ_s weight[input_ids[b, s]] · token_type_ids[b, s] · attention_mask[b, s]`.
fn model(infinite_word: Option<&str>) -> Vec<u8> {
    let weights = pb::TensorProto {
        name: "weight".to_string(),
        dims: vec![WORDS.len() as i64],
        data_type: 1,
        float_data: WORDS.iter().map(|(word, weight)| if Some(*word) == infinite_word { f32::INFINITY } else { *weight }).collect(),
        ..Default::default()
    };
    let axes = pb::TensorProto { name: "axes".to_string(), dims: vec![1], data_type: 7, int64_data: vec![1], ..Default::default() };
    let graph = pb::GraphProto {
        name: "tiny_cross_encoder".to_string(),
        node: vec![
            node("Gather", &["weight", "input_ids"], "word_weight", vec![]),
            node("Mul", &["token_type_ids", "attention_mask"], "passage_int", vec![]),
            node("Cast", &["passage_int"], "passage", vec![int_attribute("to", 1)]),
            node("Mul", &["word_weight", "passage"], "counted", vec![]),
            node("ReduceSum", &["counted", "axes"], "logits", vec![int_attribute("keepdims", 1)]),
        ],
        initializer: vec![weights, axes],
        input: vec![int64_input("input_ids"), int64_input("attention_mask"), int64_input("token_type_ids")],
        output: vec![scores_output()],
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
