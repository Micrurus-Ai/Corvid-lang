//! B51 N2: a Hugging Face `tokenizer.json` encodes text to the ids a model
//! takes, decodes them back, and counts tokens. The tokenizer is written in
//! the test, so nothing is downloaded or committed.
#![cfg(feature = "tokenizer")]

use corvid_models::{ModelError, ModelFormat, TokenizerFile};
use std::path::Path;

/// A word-level tokenizer: words split on whitespace, three known words.
const TOKENIZER: &str = r#"{
  "version": "1.0", "truncation": null, "padding": null, "added_tokens": [],
  "normalizer": null, "pre_tokenizer": {"type": "Whitespace"}, "post_processor": null,
  "decoder": null,
  "model": {"type": "WordLevel", "vocab": {"[UNK]": 0, "hello": 1, "world": 2, "corvid": 3}, "unk_token": "[UNK]"}
}"#;

fn open() -> TokenizerFile {
    TokenizerFile::from_bytes("models/tokenizer.json", TOKENIZER.as_bytes()).expect("the tokenizer opens")
}

#[test]
fn text_encodes_to_ids_and_back_and_counts() {
    let tokenizer = open();
    assert_eq!(tokenizer.encode("hello corvid world").unwrap(), vec![1, 3, 2]);
    assert_eq!(tokenizer.encode("hello stranger").unwrap(), vec![1, 0], "an unknown word is the unknown token");
    assert_eq!(tokenizer.count("hello hello hello").unwrap(), 3);
    assert_eq!(tokenizer.decode(&[1, 2]).unwrap(), "hello world");
}

#[test]
fn an_id_that_is_not_a_token_is_refused_not_wrapped() {
    let tokenizer = open();
    assert!(matches!(tokenizer.decode(&[-1]), Err(ModelError::RunFailed { .. })));
    assert!(matches!(tokenizer.decode(&[i64::from(u32::MAX) + 1]), Err(ModelError::RunFailed { .. })));
}

#[test]
fn the_identity_is_the_files_sha256_and_the_format_is_known_by_its_name() {
    let tokenizer = open();
    assert_eq!(tokenizer.identity().format, ModelFormat::Tokenizer);
    assert_eq!(tokenizer.identity().sha256, corvid_models::sha256_hex(TOKENIZER.as_bytes()));
    assert_eq!(ModelFormat::of(Path::new("models/tokenizer.json")), Some(ModelFormat::Tokenizer));
    assert_eq!(ModelFormat::of(Path::new("models/qwen.tokenizer.json")), Some(ModelFormat::Tokenizer));
    assert_eq!(ModelFormat::of(Path::new("models/config.json")), None);
}

#[test]
fn a_file_that_is_not_a_tokenizer_is_refused() {
    assert!(matches!(
        TokenizerFile::from_bytes("models/tokenizer.json", b"{\"not\": \"a tokenizer\"}"),
        Err(ModelError::Invalid { .. })
    ));
}
