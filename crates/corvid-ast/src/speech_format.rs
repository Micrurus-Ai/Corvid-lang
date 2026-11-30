//! The audio formats a model that `speaks:` may declare (AI breadth B2),
//! shared by the `model` declaration's checker and the runtime that asks the
//! provider for that format and checks the answer is in it.
//!
//! ```corvid
//! model narrator:
//!     provider: openai
//!     name: "gpt-4o-mini-tts"
//!     speaks: mp3
//!     voice: "alloy"
//!     effects: speech_call
//! ```
//!
//! Each is a format an `Upload<Audio>` accepts, so speech a program makes
//! can be sent back in, and a transcription model reads it.

/// A speech format: the name written after `speaks:`, which is also the
/// provider's name for it, and its media type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeechFormat {
    pub name: &'static str,
    pub media_type: &'static str,
}

/// Every format `speaks:` accepts.
pub const SPEECH_FORMATS: [SpeechFormat; 3] = [
    SpeechFormat { name: "mp3", media_type: "audio/mpeg" },
    SpeechFormat { name: "wav", media_type: "audio/wav" },
    SpeechFormat { name: "flac", media_type: "audio/flac" },
];

/// The format `speaks: <name>` declares, or `None` for a name that is not
/// one.
pub fn speech_format(name: &str) -> Option<SpeechFormat> {
    SPEECH_FORMATS.into_iter().find(|format| format.name == name)
}
