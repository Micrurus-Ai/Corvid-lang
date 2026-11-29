//! Transcribing (B51 N4c), as OpenAI's reference decodes: the audio is
//! padded and cut into 30-second windows; each window is decoded greedily
//! under Whisper's timestamp rules into segments with a start and an end;
//! a window the model hears as silence gives none. The weights are read on
//! the first transcript and kept, and one transcript is made at a time.

use super::mel::SAMPLE_RATE;
use super::WhisperModel;
use crate::device::{compute_device, ComputeDevice};
use crate::error::ModelError;
use candle_core::{Device, IndexOp, Tensor};
use candle_transformers::models::whisper::{self as m, audio, model::Whisper};

/// One stretch of speech: when it starts and ends in the recording, what
/// was said, and how sure the model was.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// The mean log probability of the segment's window, as the reference
    /// judges a window by (below -1 it would try again with sampling).
    pub average_log_probability: f64,
    /// How likely the model thought the window held no speech.
    pub no_speech_probability: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    /// The language a multilingual model heard, as Whisper names it
    /// (`en`); `None` for an English-only model.
    pub language: Option<String>,
    pub segments: Vec<SpeechSegment>,
    pub device: ComputeDevice,
}

/// The weights and the device they were read onto.
pub(super) struct Loaded {
    model: Whisper,
    device: Device,
    kind: ComputeDevice,
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Whisper on {}", self.kind.name())
    }
}

/// The reference's thresholds for a window that holds no speech.
const NO_SPEECH_THRESHOLD: f64 = 0.6;
const LOG_PROBABILITY_THRESHOLD: f64 = -1.0;
/// Seconds per timestamp step.
const TIMESTAMP_STEP: f64 = 0.02;

/// The ids decoding steers by, read from the tokenizer.
struct Specials {
    start: u32,
    end: u32,
    transcribe: u32,
    no_timestamps: u32,
    /// The first timestamp, `<|0.00|>`, when the model has them.
    timestamp_begin: Option<u32>,
    no_speech: Option<u32>,
    /// The language tokens, between `<|startoftranscript|>` and
    /// `<|translate|>`, for a multilingual model.
    languages: Vec<(u32, String)>,
    /// Ids the tokenizer does not know or decoding must never choose.
    suppressed: Vec<u32>,
}

impl WhisperModel {
    fn specials(&self) -> Result<Specials, String> {
        let id = |token: &str| self.token_id(token).ok_or_else(|| format!("its tokenizer has no `{token}`"));
        let start = id(m::SOT_TOKEN)?;
        let translate = self.token_id(m::TRANSLATE_TOKEN);
        let languages = if self.info().multilingual {
            let last = translate.ok_or_else(|| "a multilingual model's tokenizer has no `<|translate|>`".to_string())?;
            (start + 1..last)
                .filter_map(|id| {
                    let token = self.tokenizer.id_to_token(id)?;
                    let code = token.strip_prefix("<|")?.strip_suffix("|>")?.to_string();
                    Some((id, code))
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut suppressed: Vec<u32> = self.config.suppress_tokens.clone();
        suppressed.extend([start, id(m::TRANSCRIBE_TOKEN)?, id(m::NO_TIMESTAMPS_TOKEN)?]);
        suppressed.extend(translate);
        suppressed.extend(languages.iter().map(|(id, _)| *id));
        let known = self.tokenizer.get_vocab_size(true) as u32;
        suppressed.extend(known..self.config.vocab_size as u32);
        let no_speech = m::NO_SPEECH_TOKENS.iter().find_map(|token| self.token_id(token));
        suppressed.extend(no_speech);
        Ok(Specials {
            start,
            end: id(m::EOT_TOKEN)?,
            transcribe: id(m::TRANSCRIBE_TOKEN)?,
            no_timestamps: id(m::NO_TIMESTAMPS_TOKEN)?,
            timestamp_begin: self.token_id("<|0.00|>"),
            no_speech,
            languages,
            suppressed,
        })
    }

    /// Transcribe `samples`, 16 kHz mono, giving each segment to
    /// `segment` as its window is decoded.
    pub fn transcribe(&self, samples: &[f32], mut segment: impl FnMut(&SpeechSegment)) -> Result<Transcript, ModelError> {
        self.transcribe_until(samples, |found| {
            segment(found);
            std::ops::ControlFlow::Continue(())
        })
    }

    /// [`Self::transcribe`], stopping when `segment` breaks: a reader that
    /// no longer wants the transcript stops the decoding, and the
    /// transcript holds the segments given so far.
    pub fn transcribe_until(
        &self,
        samples: &[f32],
        mut segment: impl FnMut(&SpeechSegment) -> std::ops::ControlFlow<()>,
    ) -> Result<Transcript, ModelError> {
        let failed = |reason: String| ModelError::RunFailed { path: self.identity().path.clone(), reason };
        let specials = self.specials().map_err(&failed)?;
        let mut loaded = self.weights.lock().map_err(|_| failed("an earlier transcript failed".to_string()))?;
        if loaded.is_none() {
            let (device, kind) = compute_device();
            let model = self.read_weights(&device).map_err(&failed)?;
            *loaded = Some(Loaded { model, device, kind });
        }
        let Loaded { model, device, kind } = loaded.as_mut().expect("read above");
        let (device, kind) = (device.clone(), *kind);

        // As the reference does, the audio is padded with 30 seconds of
        // silence, so every window the content reaches is a whole one.
        let content_frames = samples.len().div_ceil(m::HOP_LENGTH);
        let mut padded = samples.to_vec();
        padded.extend(std::iter::repeat_n(0.0f32, m::N_SAMPLES));
        let mel = audio::pcm_to_mel(&self.config, &padded, &self.filters());
        let bins = self.config.num_mel_bins;
        let mel = Tensor::from_vec(mel.clone(), (1, bins, mel.len() / bins), &device).map_err(|e| failed(e.to_string()))?;

        let mut language = None;
        let mut segments = Vec::new();
        let mut seek = 0;
        while seek < content_frames {
            let window = mel.narrow(2, seek, m::N_FRAMES).map_err(|e| failed(e.to_string()))?;
            let offset_seconds = (seek * m::HOP_LENGTH) as f64 / SAMPLE_RATE;
            let window_seconds = (m::N_FRAMES.min(content_frames - seek) * m::HOP_LENGTH) as f64 / SAMPLE_RATE;
            let decoded = decode_window(model, &specials, &window, &mut language, &device).map_err(&failed)?;
            seek += m::N_FRAMES;
            if decoded.no_speech_probability > NO_SPEECH_THRESHOLD
                && decoded.average_log_probability < LOG_PROBABILITY_THRESHOLD
            {
                continue;
            }
            for piece in split_segments(&decoded.tokens, &specials, window_seconds) {
                let text = self.tokenizer.decode(&piece.tokens, true).map_err(|e| failed(e.to_string()))?;
                let text = text.trim().to_string();
                if text.is_empty() {
                    continue;
                }
                let found = SpeechSegment {
                    start_ms: ((offset_seconds + piece.start) * 1000.0).round() as u64,
                    end_ms: ((offset_seconds + piece.end) * 1000.0).round() as u64,
                    text,
                    average_log_probability: decoded.average_log_probability,
                    no_speech_probability: decoded.no_speech_probability,
                };
                let stop = segment(&found).is_break();
                segments.push(found);
                if stop {
                    return Ok(Transcript { language, segments, device: kind });
                }
            }
        }
        Ok(Transcript { language, segments, device: kind })
    }

    fn read_weights(&self, device: &Device) -> Result<Whisper, String> {
        let path = self.folder().join("model.safetensors");
        // SAFETY: the file is opened read-only and not changed while mapped;
        // its identity was hashed when the program was checked.
        let weights = unsafe { candle_nn::VarBuilder::from_mmaped_safetensors(&[path], m::DTYPE, device) }
            .map_err(|error| format!("its weights cannot be read: {error}"))?;
        Whisper::load(&weights, self.config.clone()).map_err(|error| format!("its weights cannot be read: {error}"))
    }
}

struct DecodedWindow {
    tokens: Vec<u32>,
    average_log_probability: f64,
    no_speech_probability: f64,
}

/// Decode one 30-second window greedily, under the timestamp rules.
fn decode_window(
    model: &mut Whisper,
    specials: &Specials,
    mel: &Tensor,
    language: &mut Option<String>,
    device: &Device,
) -> Result<DecodedWindow, String> {
    let e = |error: candle_core::Error| error.to_string();
    let audio = model.encoder.forward(mel, true).map_err(e)?;
    let mut prompt = vec![specials.start];
    if !specials.languages.is_empty() {
        let (id, code) = detect_language(model, specials, &audio, device)?;
        *language = Some(code);
        prompt.extend([id, specials.transcribe]);
    }
    if specials.timestamp_begin.is_none() {
        prompt.push(specials.no_timestamps);
    }
    let mut tokens = prompt.clone();
    let mut sum_log_probability = 0.0;
    let mut no_speech_probability = 0.0;
    let limit = model.config.max_target_positions / 2;
    for step in 0..limit {
        let input = Tensor::new(tokens.as_slice(), device).and_then(|t| t.unsqueeze(0)).map_err(e)?;
        let hidden = model.decoder.forward(&input, &audio, step == 0).map_err(e)?;
        let (_, length, _) = hidden.dims3().map_err(e)?;
        let logits = model.decoder.final_linear(&hidden.i((..1, length - 1..)).map_err(e)?).map_err(e)?;
        let logits: Vec<f32> = logits.i(0).and_then(|t| t.i(0)).and_then(|t| t.to_vec1()).map_err(e)?;
        if step == 0 {
            if let Some(token) = specials.no_speech {
                no_speech_probability = softmax_at(&logits, token as usize);
            }
        }
        let allowed = allowed(&logits, &tokens[prompt.len()..], specials);
        let log_probabilities = log_softmax(&allowed);
        let next = argmax(&allowed);
        sum_log_probability += log_probabilities[next];
        let next = next as u32;
        if next == specials.end {
            break;
        }
        tokens.push(next);
    }
    let sampled = tokens.split_off(prompt.len());
    let average_log_probability = sum_log_probability / (sampled.len() + 1) as f64;
    Ok(DecodedWindow { tokens: sampled, average_log_probability, no_speech_probability })
}

fn detect_language(model: &mut Whisper, specials: &Specials, audio: &Tensor, device: &Device) -> Result<(u32, String), String> {
    let e = |error: candle_core::Error| error.to_string();
    let input = Tensor::new(&[specials.start], device).and_then(|t| t.unsqueeze(0)).map_err(e)?;
    let hidden = model.decoder.forward(&input, audio, true).map_err(e)?;
    let logits = model.decoder.final_linear(&hidden.i((..1, 0..1)).map_err(e)?).map_err(e)?;
    let logits: Vec<f32> = logits.i(0).and_then(|t| t.i(0)).and_then(|t| t.to_vec1()).map_err(e)?;
    specials
        .languages
        .iter()
        .max_by(|(a, _), (b, _)| logits[*a as usize].total_cmp(&logits[*b as usize]))
        .cloned()
        .ok_or_else(|| "a multilingual model names no language".to_string())
}

/// The logits with every token decoding may not choose next set to minus
/// infinity: the special tokens, and the timestamp rules. The first token is
/// a timestamp; timestamps come in pairs and never go back; and when the
/// timestamps together are likelier than any one word, a timestamp it is.
fn allowed(logits: &[f32], sampled: &[u32], specials: &Specials) -> Vec<f32> {
    let mut logits = logits.to_vec();
    for &id in &specials.suppressed {
        if let Some(logit) = logits.get_mut(id as usize) {
            *logit = f32::NEG_INFINITY;
        }
    }
    let Some(begin) = specials.timestamp_begin.map(|b| b as usize) else { return logits };
    let is_timestamp = |id: u32| id as usize >= begin;
    let split = begin.min(logits.len());
    let (text, timestamps) = logits.split_at_mut(split);
    let block = |slice: &mut [f32]| slice.iter_mut().for_each(|logit| *logit = f32::NEG_INFINITY);
    let last = sampled.last().copied();
    let before = sampled.len().checked_sub(2).map(|i| sampled[i]);
    match (last.map(is_timestamp), before.map(is_timestamp)) {
        (None, _) => block(text),
        (Some(true), Some(true)) => block(timestamps),
        (Some(true), _) => {
            // A timestamp that opens a segment is followed by words, or the
            // end; text below the end token stays allowed.
            let end = specials.end as usize;
            for (id, logit) in text.iter_mut().enumerate() {
                if id != end {
                    *logit = f32::NEG_INFINITY;
                }
            }
        }
        _ => {}
    }
    if let Some(previous) = sampled.iter().rev().find(|id| is_timestamp(**id)) {
        let floor = *previous as usize - begin;
        timestamps.iter_mut().take(floor).for_each(|logit| *logit = f32::NEG_INFINITY);
    }
    let timestamp_mass = log_sum_exp(timestamps);
    let best_text = text.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    if timestamp_mass > f64::from(best_text) {
        block(text);
    }
    logits
}

struct Piece {
    start: f64,
    end: f64,
    tokens: Vec<u32>,
}

/// The window's tokens as segments: words between a pair of timestamps.
/// Words after the last timestamp run to the window's end. A model without
/// timestamps gives one segment for the window. The last window is mostly
/// padding silence, so a segment the model places after the recording ends
/// is words never said, and is dropped; every time is kept inside it.
fn split_segments(tokens: &[u32], specials: &Specials, window_seconds: f64) -> Vec<Piece> {
    raw_segments(tokens, specials, window_seconds)
        .into_iter()
        .filter(|piece| piece.start < window_seconds)
        .map(|piece| {
            let end = piece.end.min(window_seconds).max(piece.start);
            Piece { end, ..piece }
        })
        .collect()
}

fn raw_segments(tokens: &[u32], specials: &Specials, window_seconds: f64) -> Vec<Piece> {
    let Some(begin) = specials.timestamp_begin else {
        return vec![Piece { start: 0.0, end: window_seconds, tokens: tokens.to_vec() }];
    };
    let time = |id: u32| (id - begin) as f64 * TIMESTAMP_STEP;
    let mut pieces = Vec::new();
    let mut start = 0.0;
    let mut words = Vec::new();
    for &token in tokens {
        if token >= begin {
            if words.is_empty() {
                start = time(token);
            } else {
                pieces.push(Piece { start, end: time(token), tokens: std::mem::take(&mut words) });
            }
        } else {
            words.push(token);
        }
    }
    if !words.is_empty() {
        pieces.push(Piece { start, end: window_seconds, tokens: words });
    }
    pieces
}

fn argmax(logits: &[f32]) -> usize {
    logits.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(id, _)| id).unwrap_or(0)
}

fn log_sum_exp(logits: &[f32]) -> f64 {
    let max = logits.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    if max == f32::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    f64::from(max) + logits.iter().map(|l| f64::from(l - max).exp()).sum::<f64>().ln()
}

fn log_softmax(logits: &[f32]) -> Vec<f64> {
    let total = log_sum_exp(logits);
    logits.iter().map(|l| f64::from(*l) - total).collect()
}

fn softmax_at(logits: &[f32], index: usize) -> f64 {
    log_softmax(logits).get(index).map_or(0.0, |l| l.exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specials() -> Specials {
        Specials {
            start: 1,
            end: 0,
            transcribe: 2,
            no_timestamps: 3,
            timestamp_begin: Some(100),
            no_speech: None,
            languages: Vec::new(),
            suppressed: Vec::new(),
        }
    }

    /// `<|0.00|> a b <|1.00|>` is one segment; words after the last
    /// timestamp run to the window's end; a segment past the recording's
    /// end is dropped and an end past it is brought back to it.
    #[test]
    fn segments_are_words_between_timestamps_inside_the_recording() {
        let at = |seconds: f64| 100 + (seconds / TIMESTAMP_STEP).round() as u32;
        let tokens = [at(0.0), 10, 11, at(1.0), at(1.5), 12, at(9.0), at(11.0), 13];
        let pieces = split_segments(&tokens, &specials(), 8.0);
        let spans: Vec<(f64, f64, Vec<u32>)> = pieces.into_iter().map(|p| (p.start, p.end, p.tokens)).collect();
        assert_eq!(spans, vec![(0.0, 1.0, vec![10, 11]), (1.5, 8.0, vec![12])]);
    }
}
