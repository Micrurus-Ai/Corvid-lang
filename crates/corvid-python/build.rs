//! The plugin resolves Python's symbols from the library the runtime
//! opens first, so it must not link one: on macOS that takes
//! `-undefined dynamic_lookup`, which pyo3 adds for extension-module
//! builds (`PYO3_BUILD_EXTENSION_MODULE`, set in `.cargo/config.toml`).
fn main() {
    pyo3_build_config::add_extension_module_link_args();
}
