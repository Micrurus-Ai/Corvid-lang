//! A built server starts, or refuses to, as `corvid serve` does: a data
//! directory that does not exist yet is made, with the directories above
//! it, and a port another program holds is named with its address.

mod serve_support;

use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};

const NOTES: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reader: "notes.read"

traces: none

server notes:
    timeout: 30s

    route GET "/notes" -> json String requires anyone:
        return "kept"
"#;

const SETTINGS: [(&str, &str); 4] = [
    ("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET),
    ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id"),
    ("CORVID_PUBLIC_URL", "http://127.0.0.1"),
    ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret"),
];

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), NOTES).unwrap();
    dir
}

fn serve(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor"]).current_dir(dir);
    command
}

#[test]
fn a_data_directory_that_does_not_exist_is_made_by_both_servers() {
    let served = project();
    let built = project();
    let built_command = serve_support::built_server(built.path());
    for (name, dir, mut command) in [("corvid serve", served.path(), serve(served.path())), ("the built server", built.path(), built_command)] {
        let data = dir.join("state").join("server");
        if name == "corvid serve" {
            command.args(["--listen", "127.0.0.1:0"]);
        }
        command.env("CORVID_SERVE_DATA_DIR", &data).envs(SETTINGS).stderr(Stdio::piped());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        let _guard = Guard(child);
        let (status, _, _) = serve_support::request(port, "GET", "/readyz", "", &[]).expect("an answer");
        assert_eq!(status, 200, "{name} is ready");
        assert!(data.is_dir(), "{name} made {}", data.display());
    }
}

#[test]
fn a_port_another_program_holds_is_named_by_both_servers() {
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let address = format!("127.0.0.1:{port}");
    let served = project();
    let built = project();
    let served_out = serve(served.path()).args(["--listen", &address]).envs(SETTINGS).env("CORVID_SERVE_DATA_DIR", served.path().join("state")).output().unwrap();
    let built_out = serve_support::built_server(built.path())
        .env("CORVID_PORT", port.to_string())
        .env("CORVID_SERVE_DATA_DIR", built.path().join("state"))
        .envs(SETTINGS)
        .output()
        .unwrap();
    // Each server's own prefix, then the same words.
    let said = |out: &std::process::Output, prefix: &str| String::from_utf8_lossy(&out.stderr).trim().strip_prefix(prefix).map(str::to_string);
    let served_said = said(&served_out, "error: ").unwrap_or_else(|| panic!("corvid serve: {served_out:?}"));
    let built_said = said(&built_out, "corvid: ").unwrap_or_else(|| panic!("built server: {built_out:?}"));
    assert!(!served_out.status.success() && !built_out.status.success());
    assert!(served_said.starts_with(&format!("bind {address}: ")), "{served_said}");
    assert_eq!(built_said, served_said);
    drop(held);
}
