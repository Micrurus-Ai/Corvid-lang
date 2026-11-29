//! B51 N3b: a GGUF language model answers through candle on the CPU. The
//! weights are read on the first answer only; with no temperature the
//! answer is the same every time; an answer stops at `max_tokens`; a prompt
//! that leaves no room in the context is refused before anything runs.
//! Each architecture runs a tiny random-weight model written in the test.
#![cfg(feature = "gguf")]

use corvid_models::testing::TinyGguf;
use corvid_models::{GenerationSettings, GgufFile, ModelError, StopReason};

fn open(gguf: &TinyGguf) -> (tempfile::TempDir, GgufFile) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiny.gguf");
    std::fs::write(&path, gguf.write()).unwrap();
    let model = GgufFile::open(&path, "models/tiny.gguf").expect("the tiny model opens");
    (dir, model)
}

fn greedy(max_tokens: u64) -> GenerationSettings {
    GenerationSettings { temperature: None, top_p: None, max_tokens: Some(max_tokens), seed: 0 }
}

#[test]
fn each_architecture_answers_and_the_same_prompt_gets_the_same_answer() {
    for architecture in ["llama", "qwen2", "qwen3"] {
        let pre = if architecture == "llama" { "llama-bpe" } else { "qwen2" };
        let (_dir, model) = open(&TinyGguf { architecture: architecture.into(), pre: pre.into(), ..TinyGguf::default() });
        assert!(!model.weights_read(), "{architecture}: opening a model does not read its weights");
        let prompt = model.prompt_text("hello").unwrap();
        let first = model.generate(&prompt, greedy(6)).unwrap_or_else(|e| panic!("{architecture}: {e}"));
        assert!(model.weights_read(), "{architecture}: the first answer reads them");
        assert_eq!(first.prompt_tokens, model.encode(&prompt).unwrap().len() as u64);
        assert!(first.answer_tokens >= 1 || first.stop == StopReason::EndToken, "{architecture}: {first:?}");
        if first.stop == StopReason::MaxTokens {
            assert_eq!(first.answer_tokens, 6, "{architecture}");
        }
        if cfg!(not(feature = "metal")) {
            assert_eq!(first.device, corvid_models::ComputeDevice::Cpu, "{architecture}");
        }
        let second = model.generate(&prompt, greedy(6)).unwrap();
        assert_eq!(first, second, "{architecture}: no temperature gives the same answer twice");
    }
}

#[test]
fn different_weights_give_a_different_answer() {
    let answer = |seed| {
        let (_dir, model) = open(&TinyGguf { weights_seed: seed, ..TinyGguf::default() });
        model.generate("hello", greedy(12)).unwrap().text
    };
    assert_ne!(answer(1), answer(2), "the answer comes from the weights");
}

#[test]
fn a_seeded_sample_is_repeatable() {
    let (_dir, model) = open(&TinyGguf::default());
    let sampled = |seed| {
        let settings = GenerationSettings { temperature: Some(1.0), top_p: Some(0.95), max_tokens: Some(12), seed };
        model.generate("hello", settings).unwrap()
    };
    assert_eq!(sampled(7), sampled(7));
}

#[test]
fn a_prompt_that_fills_the_context_is_refused_before_anything_runs() {
    let (_dir, model) = open(&TinyGguf { context_length: 8, ..TinyGguf::default() });
    match model.generate("a b c d e f g h i j", greedy(4)) {
        Err(ModelError::RunFailed { reason, .. }) => assert!(reason.contains("context holds 8"), "{reason}"),
        other => panic!("expected the prompt to be refused, got {other:?}"),
    }
    assert!(!model.weights_read(), "refused before the weights are read");
}

#[test]
fn an_answer_stops_when_the_context_is_full() {
    let (_dir, model) = open(&TinyGguf { context_length: 12, ..TinyGguf::default() });
    let answer = model.generate("hello", GenerationSettings { max_tokens: None, ..greedy(0) }).unwrap();
    if answer.stop == StopReason::ContextFull {
        assert_eq!(answer.prompt_tokens + answer.answer_tokens, 12);
    } else {
        assert_eq!(answer.stop, StopReason::EndToken, "{answer:?}");
    }
}
