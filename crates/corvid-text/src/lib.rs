//! Text and encoding rules for Corvid (B03).
//!
//! Every rule behind the text builtin methods lives here once: the
//! interpreter and the native runtime both call these functions, so the
//! two tiers cannot disagree on an encoding or a match. The crate
//! depends on no other Corvid crate, so the checker uses it too, to
//! validate regex pattern and replacement literals with the parser the
//! runtime compiles them with.
//!
//! Text crosses every encoder as its UTF-8 bytes. Decoders return a
//! message naming the first problem and its position, counted in
//! Unicode scalar values like `String.length()`, and never panic on
//! malformed input.

pub mod address_credentials;
/// The text of [`address_credentials`], which `corvid build` writes into
/// the server it generates, beside [`library_error`] and
/// [`url_component`], so a built server's own log hides a credential in
/// an address from its environment by the rule the runtime follows.
pub const ADDRESS_CREDENTIALS_SOURCE: &str = include_str!("address_credentials.rs");
pub mod encoding;
pub mod library_error;
/// The text of [`library_error`], which `corvid build` writes into the
/// server it generates, so a built server's own log replaces the password
/// of an address by the rule every other part of Corvid follows.
pub const LIBRARY_ERROR_SOURCE: &str = include_str!("library_error.rs");
pub mod regex;
pub mod secret_names;
/// The text of [`secret_names`], which `corvid build` writes into the
/// server it generates, so a built server's own log hides the value of a
/// variable named like a secret by the rule every other part of Corvid
/// follows.
pub const SECRET_NAMES_SOURCE: &str = include_str!("secret_names.rs");
pub mod url_component;
/// The text of [`url_component`], which `corvid build` writes into the
/// server it generates, for [`address_credentials`] to decode with.
pub const URL_COMPONENT_SOURCE: &str = include_str!("url_component.rs");
pub mod uuid;

pub use encoding::{
    decode_base64, decode_base64_bytes, decode_base64_url, decode_base64_url_bytes, decode_hex,
    decode_form_component, decode_hex_bytes, form_values, decode_url_component, encode_base64, encode_base64_bytes, encode_base64_url,
    encode_base64_url_bytes, encode_hex, encode_hex_bytes, encode_url_component,
};
pub use uuid::{parse_uuid, uuid_v4_from_random, uuid_v7_from_parts};
