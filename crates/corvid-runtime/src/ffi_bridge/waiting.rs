//! The one way native code waits on the async runtime: [`wait`].
//!
//! On an arm of a `parallel:` block or fan-out, a wait suspends the arm so
//! the others run (`arm_scheduler`); anywhere else it blocks, as native code
//! always has. Every wait in the bridge and in the `#[tool]` wrappers goes
//! through here, and a test below fails on any other `block_on`, so no wait
//! can quietly hold up the arms beside it.

/// Waits for `future`. See the module documentation.
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
pub use super::arm_scheduler::wait;

/// Whether a tool or model call may go ahead; see
/// `arm_scheduler::before_tool_call` and `arm_scheduler::before_model_call`.
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
pub use super::arm_scheduler::{before_model_call, before_tool_call};

/// Whether this code runs on an arm, which can wait without blocking the
/// others; see `arm_scheduler::on_an_arm`.
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
pub(crate) use super::arm_scheduler::on_an_arm;

/// Whether this code runs on an arm. Where there is no arm scheduler there
/// are no arms.
#[cfg(any(all(windows, target_arch = "aarch64"), target_family = "wasm"))]
pub(crate) fn on_an_arm() -> bool {
    false
}

/// Whether a tool call may go ahead. Where there is no arm scheduler there
/// are no arms, so every call may.
#[cfg(any(all(windows, target_arch = "aarch64"), target_family = "wasm"))]
pub fn before_tool_call(_tool: &str, _reversible: bool) -> bool {
    true
}

/// Whether a model call may go ahead. Native code is refused by name where
/// there is no arm scheduler, so nothing here is cancelled.
#[cfg(any(all(windows, target_arch = "aarch64"), target_family = "wasm"))]
pub fn before_model_call(_prompt: &str) -> bool {
    true
}

/// Waits for `future` by blocking on `handle`. Where the arm scheduler has
/// no stack-switching backend (Windows on Arm, WebAssembly), native code is
/// refused by name, so nothing here runs arms and blocking is the whole of
/// waiting.
#[cfg(any(all(windows, target_arch = "aarch64"), target_family = "wasm"))]
pub fn wait<T: 'static>(handle: &tokio::runtime::Handle, future: impl std::future::Future<Output = T>) -> T {
    handle.block_on(future)
}

#[cfg(test)]
mod tests {
    /// Every `block_on` in the native bridge and the `#[tool]` wrappers is in
    /// `wait`. A direct one on an arm would block the whole native thread, and
    /// with it every other arm, until its call returned.
    #[test]
    fn every_native_wait_goes_through_wait() {
        let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(crate_dir.join("src/ffi_bridge"))
            .expect("the bridge's sources")
            .map(|entry| entry.expect("a bridge source").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .collect();
        files.push(crate_dir.join("../corvid-macros/src/lib.rs"));
        let allowed = ["arm_scheduler.rs", "waiting.rs"];
        let mut direct = Vec::new();
        for file in files {
            let name = file.file_name().unwrap().to_string_lossy().to_string();
            if allowed.contains(&name.as_str()) {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("a readable source");
            for (number, line) in text.lines().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") {
                    continue;
                }
                if code.contains("block_on(") {
                    direct.push(format!("{name}:{}: {}", number + 1, code));
                }
            }
        }
        assert!(direct.is_empty(), "wait through `ffi_bridge::wait`, not `block_on`:\n{}", direct.join("\n"));
    }
}
