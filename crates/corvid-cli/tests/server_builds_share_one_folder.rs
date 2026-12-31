//! Server builds that name one folder in `CORVID_SERVER_BUILD_CACHE`
//! compile there: the Rust libraries a server needs compile once, and the
//! next build compiles only its own program. Two programs with the same
//! file name still get their own servers, because each program's package
//! is named for the folder it is in, and once a server is copied out
//! nothing of its program stays in the shared folder.
//!
//! The suite's own server builds share a folder this way
//! (`serve_support::shared_server_build_folder`), which is what keeps a
//! test that builds a server to seconds.

mod serve_support;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn program(answer: &str) -> String {
    format!(
        r#"traces: none

server shop:
    route GET "/name" -> json String:
        return "{answer}"
"#
    )
}

/// A project holding `main.cor`, which answers `answer` at `/name`.
fn project(answer: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), program(answer)).unwrap();
    dir
}

/// Build `main.cor` in `dir` as a server, compiling in the shared folder;
/// what the build printed, cargo's lines among it.
fn build(dir: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["build", "main.cor", "--target=server"])
        .current_dir(dir)
        .env("CORVID_SERVER_BUILD_CACHE", serve_support::shared_server_build_folder())
        // Cargo's lines are read below, so they are asked for without colour.
        .env("CARGO_TERM_COLOR", "never")
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid build");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "build: {said}");
    said
}

/// The name of the package the build wrote for the program in `dir`.
fn package(dir: &Path) -> String {
    let manifest = std::fs::read_to_string(dir.join("target").join("server").join("Cargo.toml")).unwrap();
    manifest
        .lines()
        .find_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
        .expect("the package's name")
        .to_string()
}

/// What the shared folder still holds of that package once its server is
/// built: nothing, when the build removed what was compiled for it.
fn left_in_the_shared_folder(package: &str) -> Vec<PathBuf> {
    let release = serve_support::shared_server_build_folder().join("release");
    [release.clone(), release.join("deps"), release.join(".fingerprint")]
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(package)))
        .collect()
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What the server built in `dir` answers at `/name`.
fn answer(dir: &Path) -> String {
    let mut command = Command::new(dir.join("target").join("server").join(if cfg!(windows) { "main_server.exe" } else { "main_server" }));
    command.env("CORVID_PORT", "0").current_dir(dir).stderr(Stdio::inherit());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let _running = Running(child);
    let (status, _, body) = serve_support::request(port, "GET", "/name", "", &[]).expect("an answer");
    assert_eq!(status, 200, "{body}");
    body.as_str().expect("a string").to_string()
}

#[test]
fn a_second_server_build_compiles_only_its_own_program() {
    let first = project("first");
    let second = project("second");
    build(first.path());
    let said = build(second.path());
    let compiled: Vec<&str> = said.lines().map(str::trim_start).filter(|line| line.starts_with("Compiling ")).collect();
    assert_eq!(compiled.len(), 1, "the second build compiles one package, its own:\n{said}");
    assert!(compiled[0].starts_with(&format!("Compiling {} ", package(second.path()))), "{said}");
    assert!(!second.path().join("target").join("server").join("target").exists(), "nothing is compiled inside the project");
    assert!(!said.contains("could not be removed"), "{said}");
}

#[test]
fn two_programs_with_one_file_name_built_at_once_get_their_own_servers() {
    let north = project("north");
    let south = project("south");
    std::thread::scope(|scope| {
        scope.spawn(|| build(north.path()));
        scope.spawn(|| build(south.path()));
    });
    let (north_package, south_package) = (package(north.path()), package(south.path()));
    assert_ne!(north_package, south_package, "each program has a package of its own");
    assert_eq!(left_in_the_shared_folder(&north_package), Vec::<PathBuf>::new(), "only the libraries stay in the shared folder");
    assert_eq!(left_in_the_shared_folder(&south_package), Vec::<PathBuf>::new(), "only the libraries stay in the shared folder");
    assert_eq!(answer(north.path()), "north");
    assert_eq!(answer(south.path()), "south");
}

#[test]
fn a_folder_holding_other_files_is_refused_before_anything_is_built() {
    let dir = project("kept");
    let theirs = dir.path().join("documents");
    std::fs::create_dir(&theirs).unwrap();
    std::fs::write(theirs.join("letter.txt"), "kept").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["build", "main.cor", "--target=server"])
        .current_dir(dir.path())
        .env("CORVID_SERVER_BUILD_CACHE", &theirs)
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .output()
        .expect("run corvid build");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("`CORVID_SERVER_BUILD_CACHE` names"), "{said}");
    assert!(said.contains("holds files that are not a server build's"), "{said}");
    assert!(said.contains("Name a new or empty folder"), "{said}");
    assert_eq!(std::fs::read_to_string(theirs.join("letter.txt")).unwrap(), "kept");
    assert_eq!(std::fs::read_dir(&theirs).unwrap().count(), 1, "nothing was compiled into it");
    assert!(!dir.path().join("target").join("server").exists(), "refused before the server was written");
}
