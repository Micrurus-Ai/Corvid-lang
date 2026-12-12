//! The source of Corvid's standard library, embedded at build time.
//!
//! `import "std:io"` names a module of `std/` in this repository. The
//! compiler (`corvid-driver`) and the browser checker (`corvid-browser`)
//! both read the modules from here, so the two cannot resolve a standard
//! import to different text. This crate is data only and builds for
//! `wasm32-unknown-unknown`.

/// Each module's file name (`io.cor`) and its bytes, in name order.
pub const BUNDLED_STD: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/bundled_std.rs"));

/// The source of the standard module `name` (`io`, without `.cor`), or
/// `None` when the standard library has no such module.
pub fn source(name: &str) -> Option<&'static str> {
    BUNDLED_STD
        .iter()
        .find(|(file, _)| file.strip_suffix(".cor") == Some(name))
        .and_then(|(_, bytes)| std::str::from_utf8(bytes).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_module_is_text_and_is_found_by_its_name() {
        assert!(!BUNDLED_STD.is_empty());
        for (file, bytes) in BUNDLED_STD {
            let name = file.strip_suffix(".cor").expect("a `.cor` module");
            assert_eq!(source(name).map(str::as_bytes), Some(*bytes), "{file}");
        }
        assert_eq!(source("no_such_module"), None);
    }
}
