//! A call that fails and that nothing catches is shown where it is written,
//! in the same lines on the interpreter and as a built binary: `error:`
//! with what failed, then the file, line and column, the line itself and a
//! mark under the call. Before, a built binary printed only
//! ``corvid: `fetch`: ...``, with no place.
//!
//! The file is named by its way from the project, `src/main.cor`, never by
//! the machine's own directories: a built binary carries the place as text,
//! and a binary sent to someone else must not carry the build machine's
//! paths.
//!
//! One failing call is a connector's request to a host outside the
//! project's `[http] allow` list, which is refused before anything is sent;
//! the other is a prompt with no model named. Neither needs the network.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"effect http_read:
    cost: 1.0

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text

agent main(url: String) -> String uses http_read:
    page = fetch(url)
    return page.body()
"#;

fn run(project: &Path, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(project)
        .args(["run", "src/main.cor", "--target", target, "--mode", "real", "http://other.example.org/status"])
        .env_remove("CORVID_HTTP_ALLOW")
        .env_remove("CORVID_CONNECTOR_MODE")
        .env_remove("CORVID_MODEL")
        .env_remove("CORVID_ANSWERS")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// The lines a person reads on stderr, without the notice a native run
/// prints while it builds its binary.
fn lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|line| !line.starts_with('↻'))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_failed_call_is_shown_where_it_is_written_on_both_engines() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("corvid.toml"), "[http]\nallow = [\"api.example.com\"]\n").unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src").join("main.cor"), PROGRAM).unwrap();

    let interpreter = run(project.path(), "interpreter");
    let native = run(project.path(), "native");
    let (said, built) = (lines(&interpreter), lines(&native));

    assert_eq!(interpreter.status.code(), Some(1), "{said:#?}");
    assert_eq!(native.status.code(), Some(1), "{built:#?}");
    assert_eq!(said, built, "both engines show the failure in the same lines");

    let expected = [
        "error: tool `http` failed: URL `http://other.example.org/status` is refused: host `other.example.org` is not in \
         this project's `[http] allow` allowlist ([api.example.com]). Add it to the list or change the request URL.",
        "  --> src/main.cor:15:12",
        "   |",
        "15 |     page = fetch(url)",
        "   |            ^^^^^^^^^^",
    ];
    assert_eq!(built, expected, "{built:#?}");

    // Neither engine names the machine's own directories.
    let whole = project.path().canonicalize().unwrap();
    for (engine, output) in [("interpreter", &interpreter), ("native", &native)] {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains(&*whole.to_string_lossy()), "{engine} shows the project's own path: {stderr}");
        assert!(!stderr.contains(&*project.path().to_string_lossy()), "{engine} shows the project's own path: {stderr}");
    }
}

const PROMPT: &str = r#"prompt summarize(text: String) -> String:
    """Summarize {text}"""

agent main(text: String) -> String:
    said = summarize(text)
    return said
"#;

/// A prompt that cannot be asked, uncaught, is shown at its call on both
/// engines.
#[test]
fn a_failed_prompt_is_shown_where_it_is_written_on_both_engines() {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("corvid.toml"), "").unwrap();
    std::fs::create_dir(project.path().join("src")).unwrap();
    std::fs::write(project.path().join("src").join("main.cor"), PROMPT).unwrap();

    let interpreter = run(project.path(), "interpreter");
    let native = run(project.path(), "native");
    let (said, built) = (lines(&interpreter), lines(&native));

    assert_eq!(native.status.code(), Some(1), "{built:#?}");
    assert_eq!(said, built, "both engines show the failure in the same lines");
    assert!(built[0].starts_with("error: no model is named"), "{built:#?}");
    assert_eq!(
        built[1..],
        [" --> src/main.cor:5:12", "  |", "5 |     said = summarize(text)", "  |            ^^^^^^^^^^^^^^^"],
        "{built:#?}"
    );
}
