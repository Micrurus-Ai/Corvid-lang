//! `corvid act --server --token-file` (assistant authority B11-5): an
//! operator calls an action on a running server with a grant they made,
//! and the server holds the call to that grant and to their own authority.

mod serve_support;

use serde_json::json;
use serve_support::CSRF_SECRET;
use std::path::Path;
use std::process::{Child, Command};

const BOARD: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

action move_card(card: Int, to: String) -> String requires permission("board.edit"):
    assistants: allow "Move a card to another column."
    return "moved " + card.to_string() + " to " + to

action archive_card(card: Int) -> String requires permission("board.edit"):
    assistants: confirm "Archive a card."
    return "archived " + card.to_string()

action count(from: Int) -> Stream<Int> requires permission("board.edit"):
    assistants: allow "Count up from a number."
    yield from
    yield from + 1

traces: none

server app:
    retries answered for: 24 hours
"#;

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(dir: &Path) -> (Served, u16) {
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve")
            .arg(dir.join("main.cor"))
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .current_dir(dir),
    );
    (Served(child), port)
}

/// The person makes a grant through the server and keeps its token in a
/// file only they can read.
fn grant_file(dir: &Path, port: u16, person: &[(String, String)]) -> std::path::PathBuf {
    let body = json!({"label": "Terminal", "actions": [{"action": "move_card", "mode": "allow"}, {"action": "archive_card", "mode": "confirm"}, {"action": "count", "mode": "allow"}],"expires_in_secs": 3600});
    let (status, _, made) = serve_support::request(port, "POST", "/__delegations", &body.to_string(), person).expect("the grant is made");
    assert_eq!(status, 201, "{made}");
    let file = dir.join("grant.txt");
    std::fs::write(&file, made["token"].as_str().unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    // On Windows, the file keeps only its owner's access, as `corvid act`
    // requires of a token file.
    #[cfg(windows)]
    {
        let me = format!("{}:F", std::env::var("USERNAME").unwrap());
        let locked = std::process::Command::new("icacls").arg(&file).args(["/inheritance:r", "/grant:r", &me]).output().unwrap();
        assert!(locked.status.success(), "{}", String::from_utf8_lossy(&locked.stderr));
    }
    file
}

fn act(dir: &Path, args: &[&str]) -> (bool, String, String) {
    // `--file` and `--server` come before the action's name, since what
    // follows it is read as the action's input.
    let out = Command::new(env!("CARGO_BIN_EXE_corvid")).arg("act").arg("--file").arg(dir.join("main.cor")).args(args).current_dir(dir).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn an_operator_calls_a_signed_in_action_with_a_grant_they_made() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), BOARD).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let ana = serve_support::seed_actor(&data, "ana", "editor");
    let (_served, port) = start(dir.path());
    let token = grant_file(dir.path(), port, &ana);
    let server = format!("http://127.0.0.1:{port}");
    let token = token.to_str().unwrap();

    // The grant allows it: it runs as the person, and the result prints.
    let (ok, stdout, stderr) = act(dir.path(), &["--server", &server, "--token-file", token, "move_card", "--card", "3", "--to", "Done"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("moved 3 to Done"), "{stdout}");

    // An action that answers a stream takes no retry key, so the command
    // sends none, and the stream is sent.
    let (ok, stdout, stderr) = act(dir.path(), &["--server", &server, "--token-file", token, "count", "--from", "3"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("event: completed"), "{stdout}");

    // The grant offers this one with confirmation only, so the server says so.
    let (ok, _, stderr) = act(dir.path(), &["--server", &server, "--token-file", token, "archive_card", "--card", "3"]);
    assert!(!ok);
    assert!(stderr.contains("403") && stderr.contains("confirmation_required"), "{stderr}");

    // Input is checked here first, by the same rules as the server.
    let (ok, _, stderr) = act(dir.path(), &["--server", &server, "--token-file", token, "move_card", "--card", "three", "--to", "Done"]);
    assert!(!ok && stderr.contains("card"), "{stderr}");

    // Without a server, a signed-in action is still refused, saying how to call it.
    let (ok, _, stderr) = act(dir.path(), &["move_card", "--card", "3", "--to", "Done"]);
    assert!(!ok && stderr.contains("corvid act --server <url> --token-file <file> move_card"), "{stderr}");

    // A token is never sent over plain HTTP to another machine.
    let (ok, _, stderr) = act(dir.path(), &["--server", "http://app.example", "--token-file", token, "move_card", "--card", "3", "--to", "Done"]);
    assert!(!ok && stderr.contains("plain HTTP"), "{stderr}");
}
