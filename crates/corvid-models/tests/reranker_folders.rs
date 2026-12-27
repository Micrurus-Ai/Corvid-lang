//! AI breadth B4: a cross-encoder folder opens as a reranker, its identity
//! the SHA-256 of its three files, and scores each passage against a query
//! through pair tokenization, segment ids, padding and the attention mask.
#![cfg(all(feature = "onnx", feature = "tokenizer"))]

use corvid_models::testing::TinyCrossEncoder;
use corvid_models::{ModelError, ModelFormat, RerankerModel};

fn folder(model: TinyCrossEncoder) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    model.write(dir.path());
    dir
}

#[test]
fn a_cross_encoder_folder_is_a_reranker_and_scores_each_passage() {
    let dir = folder(TinyCrossEncoder::default());
    assert_eq!(ModelFormat::of(dir.path()), Some(ModelFormat::Reranker));
    let model = RerankerModel::open(dir.path(), "models/reranker").expect("opens");
    assert_eq!(model.identity().format, ModelFormat::Reranker);
    assert_eq!(model.identity().sha256.len(), 64);
    let passages = ["The river runs north to the sea", "The road climbs east into the hills", "unknown words only"].map(String::from);
    let scores = model.score("where does the river go", &passages).expect("scores");
    // river 5 + runs 0.5 + north 3 + sea 2; road 0.5 + climbs 0.25 + east
    // 0.25 + hills 0.125; nothing. The query's own `river` counts nothing.
    assert_eq!(scores, vec![10.5, 1.125, 0.0]);
    assert_eq!(model.score("river river river", &["the".to_string()]).unwrap(), vec![0.0], "only the passage is scored");
    assert!(model.score("q", &[]).unwrap().is_empty());
}

#[test]
fn a_long_passage_is_cut_and_the_query_never_is() {
    let dir = folder(TinyCrossEncoder { max_length: 8, ..TinyCrossEncoder::default() });
    let model = RerankerModel::open(dir.path(), "models/reranker").unwrap();
    // `[CLS] where [SEP]` and the closing `[SEP]` take four of the eight
    // tokens, so the passage keeps four: river north sea river, 5+3+2+5.
    let scores = model.score("where", &["river north sea river river river".to_string()]).unwrap();
    assert_eq!(scores, vec![15.0], "the passage is cut to the model's length");
    // A query too long to leave room is never cut to fit.
    let long = "where does the river go ".repeat(4);
    assert!(model.score(&long, &["river".to_string()]).is_err(), "the query is never cut");
}

#[test]
fn a_folder_that_is_not_a_reranker_is_refused_by_name() {
    let dir = folder(TinyCrossEncoder { labels: 2, ..TinyCrossEncoder::default() });
    match RerankerModel::open(dir.path(), "models/reranker") {
        Err(ModelError::Invalid { reason, .. }) => assert!(reason.contains("gives 2 scores per pair"), "{reason}"),
        other => panic!("{other:?}"),
    }
    let dir = folder(TinyCrossEncoder::default());
    std::fs::remove_file(dir.path().join("tokenizer.json")).unwrap();
    match RerankerModel::open(dir.path(), "models/reranker") {
        Err(ModelError::Invalid { reason, .. }) => assert!(reason.contains("`tokenizer.json` is missing"), "{reason}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_changed_file_changes_the_identity() {
    let dir = folder(TinyCrossEncoder::default());
    let before = RerankerModel::open(dir.path(), "m").unwrap().identity().sha256.clone();
    let config = dir.path().join("config.json");
    let text = std::fs::read_to_string(&config).unwrap().replace("64", "65");
    std::fs::write(&config, text).unwrap();
    assert_ne!(RerankerModel::open(dir.path(), "m").unwrap().identity().sha256, before);
}

/// A score that is not finite is `NotFinite`, which the runtime makes an
/// unusable reply `try` catches, never a broken model.
#[test]
fn a_score_that_is_not_finite_is_its_own_failure() {
    let dir = folder(TinyCrossEncoder { infinite_word: Some("sea"), ..TinyCrossEncoder::default() });
    let model = RerankerModel::open(dir.path(), "models/reranker").unwrap();
    match model.score("where", &["hills".to_string(), "the sea".to_string()]) {
        Err(ModelError::NotFinite { what, .. }) => assert_eq!(what, "a score (inf) for passage 2"),
        other => panic!("expected NotFinite, got {other:?}"),
    }
    assert_eq!(model.score("where", &["hills".to_string()]).unwrap(), vec![0.125], "a finite score is unchanged");
}
