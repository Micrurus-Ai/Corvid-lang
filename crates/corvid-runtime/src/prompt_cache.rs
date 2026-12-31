use crate::llm::{LlmRequestRef, LlmResponse, TokenUsage};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// In-process cache for prompts declared `cacheable: true`.
///
/// The key is a stable SHA-256 over the semantic call boundary, not over
/// process-local pointers: prompt name, selected model, rendered text, JSON
/// arguments, and output schema. That keeps cache hits replayable and makes
/// trace fingerprints meaningful across processes.
#[derive(Clone, Default)]
pub struct PromptCache {
    entries: Arc<Mutex<HashMap<String, LlmResponse>>>,
}

impl PromptCache {
    pub fn fingerprint(req: LlmRequestRef<'_>) -> String {
        let canonical = json!({
            "prompt": req.prompt,
            "model": req.model,
            "rendered": req.rendered,
            "args": req.args,
            "output_schema": req.output_schema,
        });
        let mut hasher = Sha256::new();
        hasher.update(canonical.to_string().as_bytes());
        encode_hex(&hasher.finalize())
    }

    pub fn get(&self, fingerprint: &str) -> Option<LlmResponse> {
        self.entries.lock().unwrap().get(fingerprint).cloned()
    }

    pub fn insert(&self, fingerprint: String, response: LlmResponse) {
        self.entries.lock().unwrap().insert(fingerprint, response);
    }

    /// `response`, kept, as a later call is given it: at no cost.
    pub fn cached_response(response: LlmResponse) -> LlmResponse {
        LlmResponse {
            usage: TokenUsage::default(),
            from_cache: true,
            ..response
        }
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    corvid_hex::encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_cache_fingerprint_is_stable_sha256_hex() {
        let args = vec![json!("ord_42")];
        let schema = json!({"type": "string"});
        let req = LlmRequestRef {
            output_type: None,
            cache_point: None,
            declared_in: None,
            tool_turn: None,
            prompt: "answer",
            model: "mock",
            rendered: "Answer ord_42",
            args: &args,
            output_schema: Some(&schema),
            sampling: Default::default(),
            messages: &[],
        };

        let first = PromptCache::fingerprint(req);
        let second = PromptCache::fingerprint(req);
        assert_eq!(first, second);
        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn the_reply_types_name_is_part_of_no_fingerprint() {
        // A cache filled before names were carried still answers: the
        // name only lets replay name a changed type.
        let schema = json!({"type": "object"});
        let unnamed = LlmRequestRef {
            output_type: None,
            cache_point: None,
            declared_in: None,
            tool_turn: None,
            prompt: "extract",
            model: "mock",
            rendered: "Read the document",
            args: &[],
            output_schema: Some(&schema),
            sampling: Default::default(),
            messages: &[],
        };
        let named = LlmRequestRef { output_type: Some("Invoice"), ..unnamed };
        assert_eq!(PromptCache::fingerprint(named), PromptCache::fingerprint(unnamed));
    }
}
