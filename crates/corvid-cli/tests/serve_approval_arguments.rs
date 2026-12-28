//! A reviewer is shown what they are asked to approve: the arguments of
//! the `approve` statement, not only its name. The queue used to keep
//! the name alone, so "CloseAsRefunded" was all a manager saw, for
//! whichever ticket and whatever reason. The test starts a real server.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command, Stdio};

const DESK: &str = r#"type CloseRequest:
    id: Int
    reason: String

agent close_as_refunded(id: Int, reason: String) -> String:
    approve CloseAsRefunded(id, reason)
    return "Ticket " + id.to_string() + " refunded"

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        helper: "tickets.use"
        manager: "approvals.decide"

traces: none

server helpdesk:
    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/refund" body CloseRequest -> json String requires authenticated:
        return close_as_refunded(body.id, body.reason)
"#;

struct Served {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_reviewer_is_shown_what_is_to_be_approved() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), DESK).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let helper = serve_support::seed_actor(&data, "hana", "helper");
    let manager = serve_support::seed_actor(&data, "mo", "manager");

    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .env("CORVID_SERVE_DATA_DIR", &data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .current_dir(dir.path())
        .stderr(Stdio::piped());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    let app = Served { child, port, _dir: dir };

    let ask = |id: i64, reason: &str| {
        let (status, _, receipt) =
            serve_support::request(app.port, "POST", "/refund", &json!({"id": id, "reason": reason}).to_string(), &helper).expect("the server answers");
        assert_eq!(status, 202, "{receipt}");
        receipt["approval_id"].as_str().expect("an approval id").to_string()
    };
    let first = ask(7, "charged twice");
    let second = ask(9, "never arrived");

    // The list shows each request's arguments, in the order written.
    let (status, _, listed) = serve_support::request(app.port, "GET", "/__approvals", "", &manager).expect("the server answers");
    assert_eq!(status, 200, "{listed}");
    let approvals = listed["approvals"].as_array().expect("a list");
    let of = |id: &str| approvals.iter().find(|approval| approval["id"] == id).unwrap_or_else(|| panic!("{id} is listed: {listed}"));
    assert_eq!(of(&first)["action"], "CloseAsRefunded");
    assert_eq!(of(&first)["arguments"], json!([7, "charged twice"]), "{listed}");
    assert_eq!(of(&second)["arguments"], json!([9, "never arrived"]), "{listed}");
    assert!(of(&first)["expires_ms"].as_u64().is_some_and(|at| at > 0), "{listed}");

    // One request, asked for by its id, shows them too.
    let (status, _, one) = serve_support::request(app.port, "GET", &format!("/__approvals/{second}"), "", &manager).expect("the server answers");
    assert_eq!((status, &one["arguments"]), (200, &json!([9, "never arrived"])), "{one}");

    // Approving the first runs the request that was shown.
    let (status, _, done) = serve_support::request(app.port, "POST", &format!("/__approvals/{first}/approve"), "", &manager).expect("the server answers");
    assert_eq!((status, &done["result"]), (200, &json!("Ticket 7 refunded")), "{done}");
}
