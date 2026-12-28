//! Percent-decoding of a URL's parts: a path segment, a query value, a
//! form body's value.
//!
//! Apart from `encoding.rs` because it reads nothing outside its own file,
//! so `corvid build` can write it into the server it generates as it is,
//! where it decodes the credentials of an address
//! ([`crate::address_credentials`]) by the rule the runtime decodes them
//! with.

/// `text.decode_url_component()`: `%XX` becomes byte `XX`; every other
/// character, including `+`, stands for itself.
pub fn decode_url_component(text: &str) -> Result<String, String> {
    decode_percent(text, false)
}

/// A query-string or form-body value (`application/x-www-form-urlencoded`):
/// as `decode_url_component`, and `+` is a space. A literal `+` arrives as
/// `%2B`.
pub fn decode_form_component(text: &str) -> Result<String, String> {
    decode_percent(text, true)
}

fn decode_percent(text: &str, plus_is_space: bool) -> Result<String, String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut chars = text.char_indices().enumerate().peekable();
    while let Some((position, (_, ch))) = chars.next() {
        if plus_is_space && ch == '+' {
            bytes.push(b' ');
            continue;
        }
        if ch != '%' {
            let mut buffer = [0u8; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        let high = chars.next().and_then(|(_, (_, c))| c.to_digit(16));
        let low = chars.next().and_then(|(_, (_, c))| c.to_digit(16));
        match (high, low) {
            (Some(high), Some(low)) => bytes.push((high << 4 | low) as u8),
            _ => {
                return Err(format!(
                    "not URL-encoded: `%` at position {position} must be followed by two hex digits"
                ))
            }
        }
    }
    utf8_text(bytes)
}

pub(crate) fn utf8_text(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|error| {
        format!(
            "the decoded bytes are not UTF-8 text (byte {} starts an invalid sequence)",
            error.utf8_error().valid_up_to()
        )
    })
}
