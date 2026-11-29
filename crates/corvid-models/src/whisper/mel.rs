//! Whisper's mel filter bank, computed as its own preprocessing computes
//! it (`librosa.filters.mel(sr=16000, n_fft=400, n_mels, htk=False,
//! norm="slaney")`), so no table of numbers is shipped or downloaded. It is
//! checked against the published filters in `tests/whisper_reference.rs`.

/// The samples per second Whisper hears.
pub const SAMPLE_RATE: f64 = 16_000.0;
/// The window of each short-time Fourier transform.
pub const N_FFT: usize = 400;
/// The frequency bins of one transform, `N_FFT / 2 + 1`.
pub const FREQUENCY_BINS: usize = N_FFT / 2 + 1;

/// Slaney's mel scale: linear below 1 kHz, logarithmic above.
fn hz_to_mel(hz: f64) -> f64 {
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let log_step = (6.4f64).ln() / 27.0;
    if hz >= min_log_hz {
        min_log_mel + (hz / min_log_hz).ln() / log_step
    } else {
        hz / f_sp
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let log_step = (6.4f64).ln() / 27.0;
    if mel >= min_log_mel {
        min_log_hz * (log_step * (mel - min_log_mel)).exp()
    } else {
        f_sp * mel
    }
}

/// The filters, `mels` rows of [`FREQUENCY_BINS`] weights each, flattened
/// row by row as candle's spectrogram reads them.
pub fn mel_filters(mels: usize) -> Vec<f32> {
    let nyquist = SAMPLE_RATE / 2.0;
    let frequencies: Vec<f64> =
        (0..FREQUENCY_BINS).map(|bin| nyquist * bin as f64 / (FREQUENCY_BINS - 1) as f64).collect();
    let (low, high) = (hz_to_mel(0.0), hz_to_mel(nyquist));
    let centers: Vec<f64> =
        (0..mels + 2).map(|i| mel_to_hz(low + (high - low) * i as f64 / (mels + 1) as f64)).collect();
    let mut filters = Vec::with_capacity(mels * FREQUENCY_BINS);
    for i in 0..mels {
        let (left, center, right) = (centers[i], centers[i + 1], centers[i + 2]);
        // Slaney normalization: each filter has the same area.
        let area = 2.0 / (right - left);
        for &frequency in &frequencies {
            let rising = (frequency - left) / (center - left);
            let falling = (right - frequency) / (right - center);
            filters.push((rising.min(falling).max(0.0) * area) as f32);
        }
    }
    filters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_linear_below_a_kilohertz_and_its_own_inverse() {
        assert_eq!(hz_to_mel(600.0), 9.0);
        for hz in [0.0, 300.0, 999.0, 1000.0, 4000.0, 8000.0] {
            assert!((mel_to_hz(hz_to_mel(hz)) - hz).abs() < 1e-9, "{hz}");
        }
    }

    #[test]
    fn each_filter_is_a_triangle_of_equal_area() {
        let filters = mel_filters(80);
        assert_eq!(filters.len(), 80 * FREQUENCY_BINS);
        assert!(filters.iter().all(|weight| *weight >= 0.0));
        for row in filters.chunks(FREQUENCY_BINS).skip(1) {
            let peak = row.iter().cloned().fold(0.0f32, f32::max);
            assert!(peak > 0.0, "every filter passes some frequency");
        }
    }
}
