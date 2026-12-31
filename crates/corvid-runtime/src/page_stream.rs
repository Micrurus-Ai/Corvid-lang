//! The script a page that streams loads: `std/ui.cor` links it, and both
//! servers send these bytes at this address.

/// Where a page loads the script from.
pub const SCRIPT_PATH: &str = "/.well-known/corvid/stream.js";

/// The script's media type.
pub const SCRIPT_TYPE: &str = "text/javascript; charset=utf-8";

/// The script: the renderer, then the module that streams into it.
pub const SCRIPT: &str = concat!(include_str!("page_stream/stream_renderer.js"), "\n", include_str!("page_stream/stream.js"));
