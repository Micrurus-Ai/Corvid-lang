//! Whether text a built program holds is blank, for a field or parameter
//! declared `where not_blank`. Native code measures the length itself and
//! asks this for the rest, so a built program and the interpreter refuse
//! the same text: both ask `corvid_ast::Refinement::admits_text`, the one
//! rule, and its idea of white space.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::strings::borrow_corvid_string;
use crate::abi::CorvidString;

/// 1 when `value` holds no character that is not white space, else 0.
///
/// # Safety
/// `value` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_text_is_blank(value: CorvidString) -> i64 {
    // SAFETY: the caller promises `value` is a live Corvid string.
    let text = unsafe { borrow_corvid_string(&value) };
    // `not_blank` with no length admits text of one character or more
    // that is not only white space; an empty text is blank too.
    i64::from(!corvid_ast::Refinement::NotBlank { length: None, message: None }.admits_text(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi_bridge::strings::{release_string, string_from_rust};

    fn blank(text: &str) -> i64 {
        let value = string_from_rust(text.to_string());
        // SAFETY: `value` is the live string just made.
        let answer = unsafe { corvid_text_is_blank(value) };
        // SAFETY: the test holds its one reference, and reads it no more.
        unsafe { release_string(value) };
        answer
    }

    #[test]
    fn white_space_of_every_kind_is_blank_and_a_character_is_not() {
        assert_eq!(blank(""), 1);
        assert_eq!(blank(" \t\n"), 1);
        assert_eq!(blank("\u{00a0}\u{2003}"), 1, "no-break and em spaces are white space, as on the interpreter");
        assert_eq!(blank(" x "), 0);
        assert_eq!(blank("é"), 0);
    }
}
