//! The archive's stamp, exported as a symbol named after it, so a native
//! build can check that the archive it links holds this runtime and this
//! interpreter. The stamp covers every workspace crate this one builds
//! from (`corvid-source-stamp`), so an edit to either changes it, and the
//! model engines it is built with, so an archive without the engines a
//! program needs is never linked in its place.

fn main() {
    let stamp = &corvid_source_stamp::closure_stamp_with_features()[..32];
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    std::fs::write(
        out.join("runtime_stamp.rs"),
        format!(
            "/// The symbol every archive holding this runtime exports.\n\
             pub const RUNTIME_STAMP_SYMBOL: &str = \"corvid_runtime_stamp_{stamp}\";\n\
             #[no_mangle]\n\
             #[used]\n\
             #[allow(non_upper_case_globals)]\n\
             pub static corvid_runtime_stamp_{stamp}: u8 = 0;\n"
        ),
    )
    .expect("write runtime stamp");
    println!("cargo:rerun-if-changed=build.rs");
}
