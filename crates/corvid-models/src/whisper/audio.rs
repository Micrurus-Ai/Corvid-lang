//! Audio as Whisper hears it (B51 N4b): WAV, MP3, FLAC or Ogg Vorbis bytes,
//! the formats `Upload<Audio>` accepts, decoded with `symphonia`, mixed to
//! one channel and resampled to 16 kHz with `rubato`. A recording that is
//! damaged anywhere is refused, never decoded with the damaged part left
//! out, since a dropped frame changes what was said.

use super::mel::SAMPLE_RATE;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Async, FixedAsync, Resampler, SincInterpolationParameters, SincInterpolationType, WindowFunction};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Why audio could not be heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioError(pub String);

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `bytes` as 16 kHz mono samples between -1 and 1.
pub fn decode_audio(bytes: &[u8]) -> Result<Vec<f32>, AudioError> {
    let refuse = |message: String| AudioError(message);
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes.to_vec())), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&Hint::new(), source, FormatOptions::default(), MetadataOptions::default())
        .map_err(|_| refuse("the audio is not WAV, MP3, FLAC or Ogg Vorbis".to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| refuse("the recording holds no audio track".to_string()))?;
    let track_id = track.id;
    let declared_frames = track.num_frames;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| refuse("the recording's audio track has no codec Corvid reads".to_string()))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|error| refuse(format!("the recording's codec cannot be decoded: {error}")))?;

    let mut interleaved: Vec<f32> = Vec::new();
    let mut layout: Option<(u32, usize)> = None;
    let mut frame: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(refuse(format!("the recording cannot be read: {error}"))),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(|error| {
            let seconds = interleaved.len() as f64 / layout.map_or(1, |(rate, channels)| rate as usize * channels) as f64;
            refuse(format!("the recording is damaged after {seconds:.2} s: {error}"))
        })?;
        let spec = (decoded.spec().rate(), decoded.spec().channels().count());
        match layout {
            None => layout = Some(spec),
            Some(first) if first != spec => {
                return Err(refuse("the recording changes its sample rate or channels part way".to_string()))
            }
            Some(_) => {}
        }
        decoded.copy_to_vec_interleaved(&mut frame);
        interleaved.extend_from_slice(&frame);
    }
    let Some((rate, channels)) = layout else {
        return Err(refuse("the recording holds no sound".to_string()));
    };
    if channels == 0 || rate == 0 {
        return Err(refuse("the recording declares no channels or no sample rate".to_string()));
    }
    // A recording that says how long it is and ends early was cut off: what
    // is missing was said too.
    let frames = (interleaved.len() / channels) as u64;
    if let Some(declared) = declared_frames {
        if frames < declared {
            return Err(refuse(format!(
                "the recording ends early: it declares {:.2} s and holds {:.2} s",
                declared as f64 / f64::from(rate),
                frames as f64 / f64::from(rate)
            )));
        }
    }
    // Every channel counts equally in what was said.
    let mono: Vec<f32> = interleaved.chunks_exact(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32).collect();
    if mono.is_empty() {
        return Err(refuse("the recording holds no sound".to_string()));
    }
    resample(&mono, rate)
}

/// `samples` at `rate` Hz, resampled to 16 kHz with a windowed sinc filter.
fn resample(samples: &[f32], rate: u32) -> Result<Vec<f32>, AudioError> {
    if f64::from(rate) == SAMPLE_RATE {
        return Ok(samples.to_vec());
    }
    let ratio = SAMPLE_RATE / f64::from(rate);
    let params = SincInterpolationParameters::new(128, WindowFunction::Blackman2)
        .oversampling_factor(256)
        .interpolation(SincInterpolationType::Quadratic);
    let failed = |error: String| AudioError(format!("the recording cannot be resampled to 16 kHz: {error}"));
    let mut resampler =
        Async::<f32>::new_sinc(ratio, 1.0, &params, 1024, 1, FixedAsync::Input).map_err(|e| failed(e.to_string()))?;
    let input = InterleavedSlice::new(samples, 1, samples.len()).map_err(|e| failed(e.to_string()))?;
    let output = resampler.process_all(&input, samples.len(), None).map_err(|e| failed(e.to_string()))?;
    Ok(output.take_data())
}
