//! `corvid serve --dev-sign-in` beyond one fixed organisation and one
//! person (market readiness, item 5a): the page signs people into the
//! organisation an invitation would name, or one a provider's claim
//! would carry, and a second local person decides what the first asked
//! for, as a reviewer at a real provider would. Each test starts a real
//! server, and every person signs in through the page itself.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command};

struct ServedApp {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for ServedApp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `program` served with `--dev-sign-in`, no provider credentials and a
/// durable state directory.
fn serve(program: &str) -> ServedApp {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    std::fs::write(&src, program).unwrap();
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .arg("serve")
        .arg(&src)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .arg("--dev-sign-in")
        .env("CORVID_SERVE_DATA_DIR", dir.path().join("state"))
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET")
        .env_remove("CORVID_PUBLIC_URL")
        .current_dir(dir.path());
    let (child, port) = serve_support::serve_on_its_own_port(&mut command);
    ServedApp { child, port, _dir: dir }
}

/// Post the page's form; the status, and the headers a browser would
/// then send (the two cookies and the CSRF header) when it signed in.
fn sign_in(app: &ServedApp, form: &str) -> (u16, Vec<(String, String)>) {
    let (status, headers, _) =
        serve_support::request_as(app.port, "POST", "/auth/dev", "application/x-www-form-urlencoded", form, &[]).expect("the page answers");
    let cookie = |wanted: &str| {
        headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .find_map(|(_, value)| value.split(';').next()?.strip_prefix(&format!("{wanted}=")).map(str::to_string))
    };
    let (Some(session), Some(csrf)) = (cookie("corvid_session"), cookie("corvid_csrf")) else { return (status, Vec::new()) };
    (status, vec![("Cookie".to_string(), format!("corvid_session={session}; corvid_csrf={csrf}")), ("X-CSRF-Token".to_string(), csrf)])
}

/// The organisation the signed-in person is in, from `/auth/session`.
fn tenant_of(app: &ServedApp, who: &[(String, String)]) -> String {
    let (status, _, session) = serve_support::request(app.port, "GET", "/auth/session", "", who).expect("session answers");
    assert_eq!(status, 200, "{session}");
    let tenant = session["actor"]["tenant"].as_str().or_else(|| session["tenant"].as_str()).or_else(|| session["actor"]["tenant_id"].as_str());
    tenant.unwrap_or_else(|| panic!("a tenant in {session}")).to_string()
}

fn page(app: &ServedApp) -> String {
    let (status, _, page) = serve_support::request(app.port, "GET", "/auth/dev", "", &[]).expect("the page answers");
    assert_eq!(status, 200, "{page}");
    page.as_str().unwrap_or_default().to_string()
}

const INVITED: &str = r#"identity workspace:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
    roles:
        member: "notes.read"

action read(id: Int) -> Int requires permission("notes.read"):
    return id
"#;

/// An app whose organisation comes from an invitation: the page asks
/// which organisation, signs the person into the one typed, and puts
/// them in `dev` when none is typed.
#[test]
fn the_page_signs_a_person_into_the_organisation_an_invitation_would_name() {
    let app = serve(INVITED);
    assert!(page(&app).contains("name=\"tenant\""), "the page asks which organisation");

    let (status, acme) = sign_in(&app, "name=ada&role=member&tenant=acme");
    assert_eq!(status, 302);
    assert_eq!(tenant_of(&app, &acme), "acme");
    let (status, unnamed) = sign_in(&app, "name=bo&role=member&tenant=");
    assert_eq!(status, 302);
    assert_eq!(tenant_of(&app, &unnamed), "dev");
    // An organisation that is not a plain name is refused, not stored.
    assert_eq!(sign_in(&app, "name=cy&role=member&tenant=a%20b").0, 400);
}

const CLAIMED: &str = r#"identity workspace:
    provider google
    provisioning:
        first_login: open
        tenant: from_claim("org") allow "acme, globex"
    roles:
        member: "notes.read"

action read(id: Int) -> Int requires permission("notes.read"):
    return id
"#;

/// An app whose organisation comes from a provider's claim, accepted
/// only from its list: the page offers exactly the list, and refuses
/// any other organisation as the provider's would be refused.
#[test]
fn the_page_offers_only_the_organisations_a_claim_may_name() {
    let app = serve(CLAIMED);
    let shown = page(&app);
    assert!(shown.contains("<option>acme</option>") && shown.contains("<option>globex</option>"), "{shown}");

    let (status, globex) = sign_in(&app, "name=ada&role=member&tenant=globex");
    assert_eq!(status, 302);
    assert_eq!(tenant_of(&app, &globex), "globex");
    assert_eq!(sign_in(&app, "name=bo&role=member&tenant=initech").0, 400, "an organisation off the list");
    assert_eq!(sign_in(&app, "name=bo&role=member").0, 400, "no organisation at all");
}

const REVIEWED: &str = r#"identity workspace:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("office")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires permission("board.edit"):
    approve WipeColumn(column)
    return column * 10
"#;

/// One local person asks for something that waits for approval, and a
/// second local person decides it: the whole review, on one's own
/// computer, with no provider. The one who asked cannot decide it.
#[test]
fn a_second_local_person_decides_what_the_first_asked_for() {
    let app = serve(REVIEWED);
    let (_, ada) = sign_in(&app, "name=ada&role=editor");
    let (_, bo) = sign_in(&app, "name=bo&role=reviewer");

    let (status, _, waiting) = serve_support::request(app.port, "POST", "/actions/wipe_column", &json!({ "column": 4 }).to_string(), &ada).expect("the action answers");
    assert_eq!(status, 202, "{waiting}");
    let id = waiting["approval_id"].as_str().expect("an approval id").to_string();

    // The person who asked holds no `approvals.decide`, so cannot decide it.
    let (status, _, refused) = serve_support::request(app.port, "POST", &format!("/__approvals/{id}/approve"), "", &ada).expect("answers");
    assert_eq!(status, 403, "{refused}");

    // The reviewer sees it waiting, and approving it runs the action.
    let (status, _, listed) = serve_support::request(app.port, "GET", "/__approvals", "", &bo).expect("the list answers");
    assert_eq!(status, 200, "{listed}");
    assert!(listed.to_string().contains(&id), "{listed}");
    let (status, _, decided) = serve_support::request(app.port, "POST", &format!("/__approvals/{id}/approve"), "", &bo).expect("answers");
    assert_eq!((status, &decided["result"]), (200, &json!(40)), "{decided}");
}
