//! B51 N4a, against the published values: Whisper's mel filters computed
//! in code must match the ones Whisper's preprocessing produces, as candle
//! ships them (`melfilters.bytes`, `melfilters128.bytes`: little-endian
//! f32, row by row). No file is downloaded by the test suite, so this runs
//! only when `CORVID_WHISPER_MEL_REFERENCE` names `<bins>|<file>` pairs,
//! separated by `;`.

use corvid_models::whisper::{mel_filters, FREQUENCY_BINS};

#[test]
#[ignore = "needs CORVID_WHISPER_MEL_REFERENCE; see the module comment"]
fn computed_mel_filters_match_the_published_ones() {
    let pairs = std::env::var("CORVID_WHISPER_MEL_REFERENCE").expect("CORVID_WHISPER_MEL_REFERENCE names the files");
    for pair in pairs.split(';').filter(|pair| !pair.is_empty()) {
        let (bins, file) = pair.split_once('|').expect("each pair is <bins>|<file>");
        let bins: usize = bins.parse().expect("a number of bins");
        let bytes = std::fs::read(file).unwrap_or_else(|e| panic!("{file}: {e}"));
        let published: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let computed = mel_filters(bins);
        assert_eq!(computed.len(), published.len(), "{bins} bins: {} weights", bins * FREQUENCY_BINS);
        let worst = computed.iter().zip(&published).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        let largest = published.iter().cloned().fold(0.0f32, f32::max);
        eprintln!("{bins} bins: the largest difference is {worst:e}, the largest weight {largest:e}");
        assert!(worst <= largest * 1e-5, "{bins} bins differ by {worst:e}");
    }
}
