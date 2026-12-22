//! What a file is, read from its first bytes: the audio formats an
//! `Upload<Audio>` accepts and the image formats an `Upload<Image>` accepts,
//! as the application contract lists them. Transcription reads it to tell a
//! provider the recording's format; speech and image generation read it to
//! hold a provider's answer to the declared format.

/// The audio's media type, when it is one the application contract accepts
/// for an `Upload<Audio>`.
pub fn audio_media_type(bytes: &[u8]) -> Option<&'static str> {
    let media = if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE".as_slice()) {
        "audio/wav"
    } else if bytes.starts_with(b"OggS") {
        "audio/ogg"
    } else if bytes.starts_with(b"fLaC") {
        "audio/flac"
    } else if bytes.starts_with(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0) {
        "audio/mpeg"
    } else {
        return None;
    };
    accepted("Audio", media)
}

/// The image's media type, when it is one the application contract accepts
/// for an `Upload<Image>`.
pub fn image_media_type(bytes: &[u8]) -> Option<&'static str> {
    let media = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        "image/webp"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else {
        return None;
    };
    accepted("Image", media)
}

/// `media` when the contract accepts it as an upload of `kind`: the
/// contract is the one list.
fn accepted(kind: &str, media: &'static str) -> Option<&'static str> {
    corvid_abi::app_contract::default_mime_for_format(kind).iter().any(|listed| listed == media).then_some(media)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_recognised_from_their_bytes_as_the_contract_lists_them() {
        assert_eq!(audio_media_type(b"RIFF\0\0\0\0WAVEfmt "), Some("audio/wav"));
        assert_eq!(audio_media_type(b"OggS\0"), Some("audio/ogg"));
        assert_eq!(audio_media_type(b"fLaC\0"), Some("audio/flac"));
        assert_eq!(audio_media_type(b"ID3\x04"), Some("audio/mpeg"));
        assert_eq!(audio_media_type(&[0xFF, 0xFB, 0x90]), Some("audio/mpeg"));
        assert_eq!(audio_media_type(b"%PDF-1.7"), None);
        assert_eq!(image_media_type(b"\x89PNG\r\n\x1a\n\0"), Some("image/png"));
        assert_eq!(image_media_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(image_media_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(image_media_type(b"GIF89a"), Some("image/gif"));
        assert_eq!(image_media_type(b"RIFF\0\0\0\0WAVEfmt "), None, "a WAV file is not an image");
        // Every format a model may be declared to make is one this recognises.
        for format in corvid_ast::SPEECH_FORMATS {
            assert!(corvid_abi::app_contract::default_mime_for_format("Audio").iter().any(|m| m == format.media_type), "{format:?}");
        }
        for format in corvid_ast::IMAGE_FORMATS {
            assert!(corvid_abi::app_contract::default_mime_for_format("Image").iter().any(|m| m == format.media_type), "{format:?}");
        }
    }
}

/// Why a route's media answer cannot be sent: `None` when `bytes` are the
/// format the route promised (`promised`, a media type of `kind`), or the
/// sentence both servers answer `500 media_response_format` with. A route
/// never sends something other than it promises.
pub fn media_answer_mismatch(kind: corvid_ast::MediaKind, promised: &str, bytes: &[u8]) -> Option<String> {
    let found = match kind {
        corvid_ast::MediaKind::Audio => audio_media_type(bytes),
        corvid_ast::MediaKind::Image => image_media_type(bytes),
    };
    if found == Some(promised) {
        return None;
    }
    let what = found.map_or_else(|| format!("bytes that are not {}", kind.word()), |found| format!("`{found}`"));
    Some(format!("the route answers `{promised}` and its body gave {what}"))
}

/// The public error code a media answer that is not its promised format is
/// answered with.
pub const MEDIA_RESPONSE_FORMAT: &str = "media_response_format";
