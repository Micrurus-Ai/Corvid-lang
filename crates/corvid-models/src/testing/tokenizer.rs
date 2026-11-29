//! A word-level tokenizer written out in full: words split on whitespace,
//! three known words and the unknown token.

/// `hello` is 1, `world` 2, `corvid` 3, and any other word is `[UNK]`, 0.
pub const WORD_TOKENIZER: &str = r#"{
  "version": "1.0", "truncation": null, "padding": null, "added_tokens": [],
  "normalizer": null, "pre_tokenizer": {"type": "Whitespace"}, "post_processor": null,
  "decoder": null,
  "model": {"type": "WordLevel", "vocab": {"[UNK]": 0, "hello": 1, "world": 2, "corvid": 3}, "unk_token": "[UNK]"}
}"#;
