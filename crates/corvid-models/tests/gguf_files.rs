//! B51 N3a: a GGUF language model's architecture, context length,
//! tokenizer and chat template all come from the one file its hash pins.
//! A family, tokenizer or pre-tokenizer Corvid does not know exactly is
//! refused by name, never guessed. The file is written in the test.
#![cfg(feature = "gguf")]

use corvid_models::testing::TinyGguf;
use corvid_models::{Architecture, GgufFile, ModelError, ModelFormat};

fn open(gguf: &TinyGguf) -> (tempfile::TempDir, Result<GgufFile, ModelError>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiny.gguf");
    std::fs::write(&path, gguf.write()).unwrap();
    let opened = GgufFile::open(&path, "models/tiny.gguf");
    (dir, opened)
}

fn refusal(gguf: TinyGguf) -> String {
    match open(&gguf).1 {
        Err(ModelError::Invalid { reason, .. }) => reason,
        other => panic!("expected the file to be refused, got {other:?}"),
    }
}

#[test]
fn the_model_is_described_by_its_own_file() {
    let gguf = TinyGguf::default();
    let (_dir, opened) = open(&gguf);
    let model = opened.expect("the tiny model opens");
    assert_eq!(model.info().architecture, Architecture::Qwen2);
    assert_eq!(model.info().context_length, 64);
    assert_eq!(model.info().end_tokens, vec![TinyGguf::id("<|im_end|>")]);
    assert_eq!(model.identity().format, ModelFormat::Gguf);
    assert_eq!(model.identity().sha256, corvid_models::sha256_hex(&gguf.write()));
    assert_eq!(ModelFormat::of(std::path::Path::new("models/Qwen.Q4_K_M.GGUF")), Some(ModelFormat::Gguf));
}

#[test]
fn text_encodes_with_the_files_merges_and_control_tokens() {
    let (_dir, opened) = open(&TinyGguf::default());
    let model = opened.unwrap();
    let ids = model.encode("<|im_start|>hello hello<|im_end|>").unwrap();
    assert_eq!(
        ids,
        vec![TinyGguf::id("<|im_start|>"), TinyGguf::id("hello"), TinyGguf::id("Ġhello"), TinyGguf::id("<|im_end|>")],
        "a control token is one token, and a space joins the word after it"
    );
    assert_eq!(model.decode(&ids).unwrap(), "hello hello", "control tokens are left out of decoded text");
    assert_eq!(model.decode(&model.encode("naïve café, 42!").unwrap()).unwrap(), "naïve café, 42!", "any text round-trips through its bytes");
}

/// Qwen splits digits one at a time; Llama 3 keeps up to three together,
/// so the same merges give a different number of tokens.
#[test]
fn each_pre_tokenizer_splits_digits_as_its_model_does() {
    let (_dir, qwen) = open(&TinyGguf::default());
    assert_eq!(qwen.unwrap().encode("12345").unwrap().len(), 5);
    let llama = TinyGguf { architecture: "llama".into(), pre: "llama-bpe".into(), ..TinyGguf::default() };
    let (_dir, llama) = open(&llama);
    let ids = llama.unwrap().encode("12345").unwrap();
    assert_eq!(ids, vec![TinyGguf::id("123"), TinyGguf::id("4"), TinyGguf::id("5")]);
}

#[test]
fn a_beginning_token_the_file_asks_for_starts_every_input_once() {
    let (_dir, opened) = open(&TinyGguf { add_bos: true, ..TinyGguf::default() });
    let model = opened.unwrap();
    let bos = TinyGguf::id("<|endoftext|>");
    assert_eq!(model.encode("hello").unwrap(), vec![bos, TinyGguf::id("hello")]);
    assert_eq!(model.encode("<|endoftext|>hello").unwrap(), vec![bos, TinyGguf::id("hello")], "never doubled");
}

#[test]
fn a_prompt_is_one_user_message_in_the_files_chat_template() {
    let (_dir, opened) = open(&TinyGguf::default());
    let model = opened.unwrap();
    assert_eq!(model.prompt_text("  Summarize this.  ").unwrap(), "<|im_start|>user\nSummarize this.<|im_end|>\n<|im_start|>assistant\n");
    let (_dir, bare) = open(&TinyGguf { chat_template: None, ..TinyGguf::default() });
    assert_eq!(bare.unwrap().prompt_text("Summarize this.").unwrap(), "Summarize this.", "a file with no template is given the text");
}

#[test]
fn what_corvid_does_not_know_exactly_is_refused_by_name() {
    let reason = refusal(TinyGguf { architecture: "falcon".into(), ..TinyGguf::default() });
    assert!(reason.contains("`falcon`") && reason.contains("`llama`, `qwen2`, `qwen3`"), "{reason}");
    let reason = refusal(TinyGguf { tokenizer_model: "bert".into(), ..TinyGguf::default() });
    assert!(reason.contains("its tokenizer is `bert`") && reason.contains("`gpt2`") && reason.contains("`llama`"), "{reason}");
    let reason = refusal(TinyGguf { tokenizer_model: "llama".into(), equal_scores: true, chat_template: None, ..TinyGguf::default() });
    assert!(reason.contains("same score"), "a SentencePiece file with no merge order is refused: {reason}");
    let reason = refusal(TinyGguf { pre: "deepseek-llm".into(), ..TinyGguf::default() });
    assert!(reason.contains("`deepseek-llm`") && reason.contains("`qwen2` and `llama-bpe`"), "{reason}");
    let reason = refusal(TinyGguf { chat_template: Some("{% for %}".into()), ..TinyGguf::default() });
    assert!(reason.contains("chat template"), "{reason}");
    let reason = refusal(TinyGguf { context_length: 0, ..TinyGguf::default() });
    assert!(reason.contains("context_length"), "{reason}");
}

#[test]
fn a_file_that_is_not_gguf_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model.gguf");
    std::fs::write(&path, b"not a model").unwrap();
    assert!(matches!(GgufFile::open(&path, "models/model.gguf"), Err(ModelError::Invalid { .. })));
}

/// A SentencePiece tokenizer (Llama 2, Mistral, Gemma): a space before the
/// text, pieces merged in score order, and any character the vocabulary
/// lacks as its UTF-8 bytes, decoded back to the same text.
#[test]
fn a_sentencepiece_tokenizer_splits_and_falls_back_to_bytes() {
    let tiny = TinyGguf { tokenizer_model: "llama".into(), architecture: "llama".into(), chat_template: None, ..TinyGguf::default() };
    let (_dir, opened) = open(&tiny);
    let model = opened.unwrap_or_else(|e| panic!("{e}"));
    let id = TinyGguf::sentencepiece_id;
    assert_eq!(model.encode("hello").unwrap(), vec![id("▁hello")]);
    assert_eq!(model.encode("hé").unwrap(), vec![id("▁"), id("h"), id("<0xC3>"), id("<0xA9>")], "é is its two UTF-8 bytes");
    assert_eq!(model.decode(&model.encode("hé hello").unwrap()).unwrap(), "hé hello");

    // A SentencePiece file adds `<s>` unless it says otherwise, as llama.cpp does.
    let (_dir, with_bos) = open(&TinyGguf { add_bos: true, ..tiny });
    assert_eq!(with_bos.unwrap().encode("hello").unwrap(), vec![id("<s>"), id("▁hello")]);
}
