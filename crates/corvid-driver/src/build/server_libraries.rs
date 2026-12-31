//! The Rust libraries a built server is made with, each at one version.
//!
//! `corvid build --target=server` compiles a small Rust crate around the
//! program's handlers. Without a lockfile cargo took whichever versions
//! were newest that day: the same program built from the same Corvid could
//! differ from one day to the next, a library's bad release would break
//! every build at once, and nobody could say what a deployed server held.
//! So Corvid ships the lockfile, writes it beside the crate, and builds
//! with `--locked`, which refuses to change it.
//!
//! There are two, since a program with a live page needs more libraries.
//! After changing the crate's dependencies (`server_render`), or to take
//! newer versions, write both again:
//!
//! ```sh
//! CORVID_UPDATE_SNAPSHOTS=1 cargo test -p corvid-driver --lib server_libraries
//! ```
//!
//! The daily dependency check reads both for known faults
//! (`.github/workflows/dependency-advisories.yml`).

/// What the generated crate is called in the lockfiles Corvid ships.
const PACKAGE: &str = "corvid_generated_server";
const PLAIN: &str = include_str!("server_libraries/plain.lock");
const LIVE: &str = include_str!("server_libraries/live.lock");

/// The lockfile of the generated crate named `package`, of a program with
/// a live page or without one. Every generated name starts alike, so its
/// place in the file, which cargo keeps in order of name, is the same.
pub(super) fn cargo_lock(package: &str, live: bool) -> String {
    let shipped = if live { LIVE } else { PLAIN };
    // A checkout on Windows may have given the file its own line endings.
    shipped.replace("\r\n", "\n").replace(&format!("name = \"{PACKAGE}\""), &format!("name = \"{package}\""))
}

#[cfg(test)]
mod tests {
    use super::super::server_render::render_server_cargo_toml;
    use super::*;

    /// The names a manifest depends on directly.
    fn asked_for(manifest: &str) -> Vec<&str> {
        manifest.split("[dependencies]\n").nth(1).unwrap().lines().filter_map(|line| line.split_once(" = ")).map(|(name, _)| name).collect()
    }

    /// The crate's own entry in `lock`, which lists what it depends on.
    fn own_entry<'a>(lock: &'a str, package: &str) -> &'a str {
        lock.split("[[package]]").find(|entry| entry.contains(&format!("name = \"{package}\""))).expect("the crate's own entry")
    }

    #[test]
    fn each_lockfile_holds_what_its_crate_asks_for() {
        for live in [false, true] {
            if std::env::var_os("CORVID_UPDATE_SNAPSHOTS").is_some() {
                write_again(live);
                continue;
            }
            let lock = cargo_lock("corvid_generated_shop_1a2b", live);
            assert!(!lock.contains(PACKAGE), "the crate is named as it was generated");
            let own = own_entry(&lock, "corvid_generated_shop_1a2b");
            let manifest = render_server_cargo_toml("corvid_generated_shop_1a2b", live);
            for name in asked_for(&manifest) {
                // A library held at two versions is listed with its own.
                let listed = own.contains(&format!("\"{name}\"")) || own.contains(&format!("\"{name} "));
                assert!(listed, "`{name}` is not in the lockfile (live: {live}); write both again, as this file says");
            }
            assert_eq!(own.matches("\n \"").count(), asked_for(&manifest).len(), "the lockfile lists a library the crate no longer asks for (live: {live}): {own}");
        }
    }

    /// Ask cargo for the versions the crate resolves to today, leaving out
    /// any that need a newer Rust than Corvid itself does.
    fn write_again(live: bool) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
        let workspace = include_str!("../../../../Cargo.toml");
        let oldest_rust = workspace.lines().find(|line| line.starts_with("rust-version = ")).expect("the oldest Rust Corvid builds with");
        let manifest = render_server_cargo_toml(PACKAGE, live).replace("edition = \"2021\"\n", &format!("edition = \"2021\"\n{oldest_rust}\n"));
        std::fs::write(dir.path().join("Cargo.toml"), manifest).unwrap();
        let made = std::process::Command::new(env!("CARGO"))
            .args(["generate-lockfile"])
            .env("CARGO_RESOLVER_INCOMPATIBLE_RUST_VERSIONS", "fallback")
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(made.success());
        let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/build/server_libraries").join(if live { "live.lock" } else { "plain.lock" });
        std::fs::copy(dir.path().join("Cargo.lock"), shipped).unwrap();
    }
}
