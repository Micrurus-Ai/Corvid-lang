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

/// One media format by name, as a route's response names it
/// (`-> audio mp3`, routes with media MR-1): a small value the syntax tree
/// stores, which gives back its [`MediaFormat`] from the lists above.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MediaName {
    Mp3,
    Wav,
    Flac,
    Png,
    Jpeg,
    Webp,
}

/// Whether a format is a sound or a picture: the word a route writes
/// before the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Audio,
    Image,
}

impl MediaKind {
    pub fn word(self) -> &'static str {
        match self {
            MediaKind::Audio => "audio",
            MediaKind::Image => "image",
        }
    }

    /// The formats of this kind, as `speaks:` or `draws:` accepts them.
    pub fn formats(self) -> &'static [MediaFormat] {
        match self {
            MediaKind::Audio => &SPEECH_FORMATS,
            MediaKind::Image => &IMAGE_FORMATS,
        }
    }
}

impl MediaName {
    const ALL: [MediaName; 6] = [MediaName::Mp3, MediaName::Wav, MediaName::Flac, MediaName::Png, MediaName::Jpeg, MediaName::Webp];

    /// The format `audio mp3` or `image png` names, when `name` is one of
    /// `kind`'s formats.
    pub fn named(kind: MediaKind, name: &str) -> Option<MediaName> {
        Self::ALL.into_iter().find(|media| media.kind() == kind && media.format().name == name)
    }

    pub fn kind(self) -> MediaKind {
        match self {
            MediaName::Mp3 | MediaName::Wav | MediaName::Flac => MediaKind::Audio,
            MediaName::Png | MediaName::Jpeg | MediaName::Webp => MediaKind::Image,
        }
    }

    pub fn format(self) -> MediaFormat {
        let name = match self {
            MediaName::Mp3 => "mp3",
            MediaName::Wav => "wav",
            MediaName::Flac => "flac",
            MediaName::Png => "png",
            MediaName::Jpeg => "jpeg",
            MediaName::Webp => "webp",
        };
        self.kind().formats().iter().copied().find(|format| format.name == name).expect("every media name is in its kind's list")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_format_has_a_name_and_back() {
        for kind in [MediaKind::Audio, MediaKind::Image] {
            for format in kind.formats() {
                let name = MediaName::named(kind, format.name).expect("named");
                assert_eq!(name.format(), *format);
                assert_eq!(name.kind(), kind);
            }
        }
        assert_eq!(MediaName::named(MediaKind::Audio, "png"), None, "an image format is not audio");
    }
}
