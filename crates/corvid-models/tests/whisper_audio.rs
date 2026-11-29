//! B51 N4b: audio is decoded to the 16 kHz mono Whisper hears. Samples at
//! 16 kHz pass through exactly; other rates are resampled with the tone
//! kept; channels are mixed equally. Audio that is not audio, is damaged
//! or is cut short is refused, never heard in part. WAV is written in the
//! test; the FLAC tone is a 4.7 KB fixture made with `afconvert`.
#![cfg(feature = "whisper")]

use corvid_models::whisper::decode_audio;

/// A 16-bit PCM WAV file of `frames` frames, each channel given by `sample`.
fn wav(rate: u32, channels: u16, frames: usize, sample: impl Fn(usize, u16) -> i16) -> Vec<u8> {
    let data_len = frames * channels as usize * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    bytes.extend_from_slice(&(channels * 2).to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data_len as u32).to_le_bytes());
    for frame in 0..frames {
        for channel in 0..channels {
            bytes.extend_from_slice(&sample(frame, channel).to_le_bytes());
        }
    }
    bytes
}

fn tone(hz: f64, rate: u32, frame: usize) -> i16 {
    (12000.0 * (2.0 * std::f64::consts::PI * hz * frame as f64 / f64::from(rate)).sin()) as i16
}

/// The frequency of a tone, from how often it crosses zero.
fn frequency(samples: &[f32]) -> f64 {
    let crossings = samples.windows(2).filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0)).count();
    crossings as f64 / 2.0 / (samples.len() as f64 / 16_000.0)
}

#[test]
fn sixteen_kilohertz_mono_passes_through_exactly() {
    let bytes = wav(16_000, 1, 1600, |frame, _| tone(440.0, 16_000, frame));
    let heard = decode_audio(&bytes).unwrap();
    assert_eq!(heard.len(), 1600);
    for (frame, sample) in heard.iter().enumerate() {
        assert_eq!(*sample, f32::from(tone(440.0, 16_000, frame)) / 32768.0, "frame {frame}");
    }
}

#[test]
fn another_rate_is_resampled_with_its_tone_kept() {
    let bytes = wav(44_100, 2, 44_100, |frame, _| tone(440.0, 44_100, frame));
    let heard = decode_audio(&bytes).unwrap();
    assert!((heard.len() as i64 - 16_000).abs() <= 2, "one second is 16000 samples, got {}", heard.len());
    assert!((frequency(&heard[1000..15000]) - 440.0).abs() < 2.0, "{}", frequency(&heard[1000..15000]));
    let peak = heard[1000..15000].iter().cloned().fold(0.0f32, f32::max);
    assert!((peak - 12000.0 / 32768.0).abs() < 0.01, "the loudness is kept: {peak}");
}

#[test]
fn channels_count_equally() {
    let bytes = wav(16_000, 2, 1600, |frame, channel| {
        let value = tone(440.0, 16_000, frame);
        if channel == 0 { value } else { -value }
    });
    let heard = decode_audio(&bytes).unwrap();
    assert!(heard.iter().all(|sample| sample.abs() < 1e-4), "opposite channels cancel");
}

#[test]
fn a_flac_recording_is_heard() {
    let heard = decode_audio(include_bytes!("fixtures/tone-440hz-22050.flac")).unwrap();
    assert!((heard.len() as i64 - 8000).abs() <= 2, "half a second is 8000 samples, got {}", heard.len());
    assert!((frequency(&heard[500..7500]) - 440.0).abs() < 2.0);
}

#[test]
fn what_is_not_whole_audio_is_refused() {
    let refused = |bytes: &[u8]| decode_audio(bytes).expect_err("refused").0;
    assert!(refused(b"not a recording at all").contains("not WAV, MP3, FLAC or Ogg Vorbis"));
    let whole = wav(16_000, 1, 16_000, |frame, _| tone(440.0, 16_000, frame));
    let cut = &whole[..whole.len() / 2];
    let reason = refused(cut);
    assert!(reason.contains("ends early") && reason.contains("1.00 s"), "{reason}");
    assert!(refused(&wav(16_000, 1, 0, |_, _| 0)).contains("no sound"));
}

/// MP3 and Ogg Vorbis, from real recordings: no encoder for either is in a
/// test, so this runs only when `CORVID_AUDIO_SAMPLES` names files,
/// separated by `;`. Each must decode whole to 16 kHz mono with sound in it.
#[test]
#[ignore = "needs CORVID_AUDIO_SAMPLES; see the comment"]
fn real_recordings_are_heard() {
    let files = std::env::var("CORVID_AUDIO_SAMPLES").expect("CORVID_AUDIO_SAMPLES names the files");
    for file in files.split(';').filter(|file| !file.is_empty()) {
        let heard = decode_audio(&std::fs::read(file).unwrap()).unwrap_or_else(|e| panic!("{file}: {e}"));
        let loudest = heard.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        eprintln!("{file}: {:.2} s, loudest {loudest:.3}", heard.len() as f64 / 16_000.0);
        assert!(loudest > 0.01 && loudest <= 1.5, "{file}: {loudest}");
    }
}
