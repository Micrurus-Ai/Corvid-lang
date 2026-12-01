//! Embeddings E5: a sentence-transformers folder opens as an embedding
//! model, its dimension read from the folder, and embeds a text by its own
//! pooling and normalization. A text longer than the model reads, and a
//! pooling Corvid does not read, are refused by name.
#![cfg(all(feature = "onnx", feature = "tokenizer"))]

use corvid_models::testing::{TinyCrossEncoder, TinySentenceEncoder};
use corvid_models::{ModelError, ModelFormat, Pooling, SentenceEncoder};

fn folder(model: TinySentenceEncoder) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    model.write(dir.path());
    dir
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn a_sentence_transformers_folder_embeds_by_its_own_pooling() {
    let dir = folder(TinySentenceEncoder::default());
    assert_eq!(ModelFormat::of(dir.path()), Some(ModelFormat::SentenceEncoder));
    let model = SentenceEncoder::open(dir.path(), "models/minilm").expect("opens");
    assert_eq!((model.dimension(), model.pooling(), model.normalizes(), model.max_length()), (2, Pooling::Mean, true, 16));
    let texts = ["river".to_string(), "the river north".to_string(), "road hills".to_string(), "nothing known".to_string()];
    let vectors = model.embed(&texts).expect("embeds");
    // Mean under the mask ([CLS] and [SEP] are zero), then length one.
    let expected = [[1.0, 0.0], [0.894_427_2, 0.447_213_6], [-0.894_427_2, -0.447_213_6], [0.0, 0.0]];
    for (vector, want) in vectors.iter().zip(expected) {
        assert!(close(vector, &want), "{vector:?} vs {want:?}");
    }
    // A shorter text in the same batch is not changed by the padding.
    let alone = model.embed(&["river".to_string()]).unwrap();
    assert!(close(&alone[0], &vectors[0]), "padding is masked out");
}

#[test]
fn the_first_token_and_unnormalized_vectors_are_the_folders_choice() {
    let dir = folder(TinySentenceEncoder { mean: false, normalize: false, ..TinySentenceEncoder::default() });
    let model = SentenceEncoder::open(dir.path(), "m").unwrap();
    assert_eq!(model.pooling(), Pooling::FirstToken);
    // The first token is [CLS], zero; nothing is normalized.
    assert!(close(&model.embed(&["river sea".to_string()]).unwrap()[0], &[0.0, 0.0]));
    let dir = folder(TinySentenceEncoder { normalize: false, ..TinySentenceEncoder::default() });
    let model = SentenceEncoder::open(dir.path(), "m").unwrap();
    // [CLS] river sea [SEP]: (0+1+0+0)/4, (0+0+1+0)/4.
    assert!(close(&model.embed(&["river sea".to_string()]).unwrap()[0], &[0.25, 0.25]));
}

#[test]
fn a_text_too_long_is_refused_never_cut() {
    let dir = folder(TinySentenceEncoder { max_seq_length: 4, ..TinySentenceEncoder::default() });
    let model = SentenceEncoder::open(dir.path(), "m").unwrap();
    assert!(model.embed(&["river sea".to_string()]).is_ok(), "four tokens fit");
    match model.embed(&["river sea north".to_string()]) {
        Err(ModelError::RunFailed { reason, .. }) => {
            assert!(reason.contains("is 5 tokens, and the model reads at most 4") && reason.contains("text.chunks"), "{reason}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pooling_corvid_does_not_read_is_refused() {
    let dir = folder(TinySentenceEncoder { other_pooling: Some("pooling_mode_max_tokens"), ..TinySentenceEncoder::default() });
    match SentenceEncoder::open(dir.path(), "m") {
        Err(ModelError::Invalid { reason, .. }) => assert!(reason.contains("pools with `pooling_mode_max_tokens`"), "{reason}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_kind_of_folder_is_told_apart() {
    let encoder = folder(TinySentenceEncoder::default());
    let reranker = tempfile::tempdir().unwrap();
    TinyCrossEncoder::default().write(reranker.path());
    assert_eq!(ModelFormat::of(encoder.path()), Some(ModelFormat::SentenceEncoder));
    assert_eq!(ModelFormat::of(reranker.path()), Some(ModelFormat::Reranker));
}
