//! Start-time refusals through a real `corvid serve`. Encryption at rest
//! K3: a database's data
//! key is required before the server binds, whether the database is
//! declared in the served file or in a module it imports (B43 SH-1a moved
//! the check onto the program's one requirements list; before, an imported
//! module's key was read only at its first use).

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MAIN: &str = r#"import "./billing" as billing

traces: none

server api:
    route GET "/health" -> json String:
        return "ok"
"#;

const BILLING: &str = r#"database billing:
    engine: sqlite
    location: "billing.sqlite"
    encryption: key(secret("CORVID_TEST_IMPORTED_BILLING_KEY"))

table Customer:
    key id: Int
    stripe_key: Secret
"#;

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

#[test]
fn an_imported_databases_missing_data_key_refuses_to_start() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), MAIN).unwrap();
    std::fs::write(dir.path().join("billing.cor"), BILLING).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut child = Command::new(corvid_bin())
        .args(["serve", "main.cor", "--listen", &format!("127.0.0.1:{port}")])
        .current_dir(dir.path())
        .env_remove("CORVID_TEST_IMPORTED_BILLING_KEY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the server started without the imported database's data key");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut stderr = String::new();
    child.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    assert!(!status.success(), "{stderr}");
    assert!(stderr.contains("cannot start"), "{stderr}");
    assert!(stderr.contains("CORVID_TEST_IMPORTED_BILLING_KEY"), "{stderr}");
}

/// A declared `openai` embedder without its key refuses to start, instead
/// of serving retrieval that quietly falls back to lexical search.
#[test]
fn a_declared_openai_embedder_without_its_key_refuses_to_start() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), "traces: none\n\nserver api:\n    route GET \"/health\" -> json String:\n        return \"ok\"\n").unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "[rag]\nembedder = \"openai\"\n").unwrap();
    let out = Command::new(corvid_bin())
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .current_dir(dir.path())
        .env_remove("OPENAI_API_KEY")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("cannot start") && stderr.contains("needs `OPENAI_API_KEY`"), "{stderr}");
}
