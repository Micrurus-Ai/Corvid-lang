mod serve_support;

use serde_json::json;
use serve_support::{request, request_as};
use std::process::{Child, Command, Stdio};

struct Club(Child);
impl Drop for Club {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_page_and_an_assistant_nominate_books_without_a_provider() {
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/reading_club");
    let dir = tempfile::tempdir().unwrap();
    for file in ["corvid.toml", "src/main.cor", "answers/discuss.jsonl"] {
        let dest = dir.path().join(file);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::copy(source.join(file), dest).unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let corvid = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_corvid"));
        cmd.current_dir(dir.path());
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("CORVID_")
                || name.to_string_lossy().ends_with("_API_KEY")
            {
                cmd.env_remove(name);
            }
        }
        cmd
    };
    for step in ["plan", "up"] {
        assert!(corvid().args(["migrate", step]).status().unwrap().success());
    }
    let (child, port) = serve_support::serve_on_its_own_port(
        corvid()
            .args(["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"])
            .stderr(Stdio::null()),
    );
    let _club = Club(child);
    let form = "application/x-www-form-urlencoded";
    let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nominate","arguments":{"book":"Emma"}}}).to_string();
    assert_eq!(request(port, "POST", "/mcp", &call, &[]).unwrap().0, 401);
    let (status, headers, _) =
        request_as(port, "POST", "/auth/dev", form, "name=Ana&role=member", &[]).unwrap();
    assert_eq!(status, 302);
    let cookies: Vec<_> = headers
        .iter()
        .filter(|(k, _)| k == "set-cookie")
        .map(|(_, v)| v.split(';').next().unwrap())
        .collect();
    let csrf = cookies
        .iter()
        .find_map(|s| s.strip_prefix("corvid_csrf="))
        .unwrap();
    let session = vec![("Cookie".into(), cookies.join("; "))];
    let browser = serve_support::with(&session, ("Accept", "text/html"));
    let page = || {
        let (status, _, page) = request(port, "GET", "/", "", &browser).unwrap();
        assert_eq!(status, 200);
        page.as_str().unwrap().to_owned()
    };
    assert!(page().contains("action=\"/actions/nominate\""));
    let post = serve_support::with(&browser, ("Referer", "http://localhost/"));
    let body = format!("book=Dracula&corvid_csrf={csrf}");
    assert_eq!(
        request_as(port, "POST", "/actions/nominate", form, &body, &post)
            .unwrap()
            .0,
        303
    );
    let first = page();
    assert!(first.contains("letters") && !first.contains("matchmaking"));
    let assistant = serve_support::with(&session, ("X-CSRF-Token", csrf));
    let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}).to_string();
    let (_, _, tools) = request(port, "POST", "/mcp", &list, &assistant).unwrap();
    assert_eq!(tools["result"]["tools"][0]["name"], "nominate");
    let (status, _, reply) = request(port, "POST", "/mcp", &call, &assistant).unwrap();
    assert_eq!(status, 200);
    assert_eq!(reply["result"]["structuredContent"]["status"], "done");
    let both = page();
    assert!(both.contains("letters") && both.contains("matchmaking"));
}
