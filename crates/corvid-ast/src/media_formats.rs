//! The formats a model that makes media may declare: `speaks:` an audio
//! format (AI breadth B2) and `draws:` an image format (B3). Shared by the
//! `model` declaration's checker and the runtime, which asks the provider
//! for that format and checks the answer is in it.
//!
//! ```corvid
//! model narrator:
//!     provider: openai
//!     name: "gpt-4o-mini-tts"
//!     speaks: mp3
//!     voice: "alloy"
//!     effects: speech_call
//!
//! model painter:
//!     provider: openai
//!     name: "gpt-image-1"
//!     draws: png
//!     size: "1024x1024"
//!     effects: image_call
//! ```
//!
//! Each is a format the application contract accepts as an upload of its
//! kind (`Upload<Audio>`, `Upload<Image>`), so what a program makes can be
//! sent back in.

/// A media format: the name written after `speaks:` or `draws:`, which is
/// also the provider's name for it, and its media type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaFormat {
    pub name: &'static str,
    pub media_type: &'static str,
}

/// Every format `speaks:` accepts.
pub const SPEECH_FORMATS: [MediaFormat; 3] = [
    MediaFormat { name: "mp3", media_type: "audio/mpeg" },
    MediaFormat { name: "wav", media_type: "audio/wav" },
    MediaFormat { name: "flac", media_type: "audio/flac" },
];

/// Every format `draws:` accepts.
pub const IMAGE_FORMATS: [MediaFormat; 3] = [
    MediaFormat { name: "png", media_type: "image/png" },
    MediaFormat { name: "jpeg", media_type: "image/jpeg" },
    MediaFormat { name: "webp", media_type: "image/webp" },
];

/// The format `speaks: <name>` declares, or `None` for a name that is not
/// one.
pub fn speech_format(name: &str) -> Option<MediaFormat> {
    SPEECH_FORMATS.into_iter().find(|format| format.name == name)
}

/// The format `draws: <name>` declares, or `None` for a name that is not
/// one.
pub fn image_format(name: &str) -> Option<MediaFormat> {
    IMAGE_FORMATS.into_iter().find(|format| format.name == name)
}
