//! `corvid` and its Python plugin are two files. When they come from two
//! versions, a program that calls Python is told so, and which command
//! brings them together: it depends on where the plugin came from. The
//! plugin here is a real library that speaks an older version.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAIN: &str = r#"import python "math" as math effects: pure:
    fn sqrt(value: Float) -> Float

agent main() -> Float:
    return math.sqrt(9.0)
"#;

fn plugin_name() -> String {
    format!("{}corvid_python{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX)
}

/// A library that answers the version question as version 2 did.
fn older_plugin(dir: &Path) -> PathBuf {
    let source = dir.join("older.rs");
    fs::write(&source, "#[no_mangle]\npub extern \"C\" fn corvid_python_abi() -> u32 {\n    2\n}\n").unwrap();
    let library = dir.join(plugin_name());
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let built = Command::new(rustc).args(["--edition=2021", "--crate-type=cdylib", "-o"]).arg(&library).arg(&source).current_dir(dir).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    library
}

/// This build's `corvid`, as a file in another directory.
fn corvid_in(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let built = Path::new(env!("CARGO_BIN_EXE_corvid"));
    let placed = dir.join(built.file_name().unwrap());
    if fs::hard_link(built, &placed).is_err() {
        fs::copy(built, &placed).unwrap();
    }
    placed
}

/// What `corvid run` says, and that it stopped by refusing.
fn refusal(corvid: &Path, dir: &Path, plugin: Option<&Path>) -> String {
    let main = dir.join("main.cor");
    fs::write(&main, MAIN).unwrap();
    let mut command = Command::new(corvid);
    command.arg("run").arg(&main).current_dir(dir).env_remove("CORVID_PYTHON_PLUGIN");
    if let Some(plugin) = plugin {
        command.env("CORVID_PYTHON_PLUGIN", plugin);
    }
    let output = command.output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(1), "a refusal, not a crash: {said}");
    assert!(said.contains("is from another version of Corvid: it speaks plugin version 2, and this `corvid` needs version "), "{said}");
    // The refusal is the last thing said: nothing crashed on the way out.
    let stderr = String::from_utf8_lossy(&output.stderr);
    let after: Vec<&str> = stderr.lines().skip_while(|line| !line.contains("is from another version of Corvid")).skip(1).filter(|line| !line.trim().is_empty()).collect();
    assert!(after.is_empty(), "nothing after the refusal: {stderr}");
    said
}

#[test]
fn an_older_plugin_is_refused_with_the_command_that_replaces_it() {
    let dir = tempfile::tempdir().unwrap();
    let older = older_plugin(dir.path());

    // An installed `corvid`: `bin/corvid` and `lib/<plugin>`.
    let installed = corvid_in(&dir.path().join("installed/bin"));
    let lib = dir.path().join("installed/lib");
    fs::create_dir_all(&lib).unwrap();
    fs::copy(&older, lib.join(plugin_name())).unwrap();
    let said = refusal(&installed, dir.path(), None);
    let script = if cfg!(windows) { "install/install.ps1 | iex`" } else { "install/install.sh | sh`" };
    assert!(said.contains("Install Corvid again") && said.contains(script), "{said}");

    // A cargo build, debug and release.
    for (profile, command) in [("debug", "`cargo build -p corvid-python`"), ("release", "`cargo build --release -p corvid-python`")] {
        let target = dir.path().join("target").join(profile);
        let built = corvid_in(&target);
        fs::write(target.join(".cargo-lock"), "").unwrap();
        fs::copy(&older, target.join(plugin_name())).unwrap();
        let said = refusal(&built, dir.path(), None);
        assert!(said.contains(command), "{said}");
    }

    // One the setting names.
    let said = refusal(Path::new(env!("CARGO_BIN_EXE_corvid")), dir.path(), Some(&older));
    assert!(said.contains("`CORVID_PYTHON_PLUGIN` names it: remove that setting"), "{said}");
}
