use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::Connection;
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn personal_executive_agent_root() -> PathBuf {
    repo_root()
        .join("examples")
        .join("backend")
        .join("personal_executive_agent")
}

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

fn execute_sql_dir(conn: &Connection, dir: &Path, expected_migrations: usize) {
    let mut migrations = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("read migration dir {}: {err}", dir.display()))
        .map(|entry| entry.expect("migration entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sql"))
        .collect::<Vec<_>>();
    migrations.sort();

    assert_eq!(migrations.len(), expected_migrations, "migration count");
    for migration in migrations {
        let sql = fs::read_to_string(&migration)
            .unwrap_or_else(|err| panic!("read migration {}: {err}", migration.display()));
        conn.execute_batch(&sql)
            .unwrap_or_else(|err| panic!("execute migration {}: {err}", migration.display()));
    }
}

#[test]
fn release_policy_defines_channels_semver_and_blockers() {
    let policy = fs::read_to_string(repo_root().join("docs").join("release-policy.md"))
        .expect("read release policy");

    for required in [
        "## Channels",
        "### Nightly",
        "### Beta",
        "### Stable",
        "## SemVer Scope",
        "## Stability Classes",
        "## Breaking Change Rules",
        "## Release Blockers",
        "## Key Rotation",
        "## Maintainer Signoff",
        "signed binaries",
        "SHA256SUMS.txt",
        "corvid upgrade check PATH",
        "corvid claim audit",
    ] {
        assert!(
            policy.contains(required),
            "release policy is missing `{required}`"
        );
    }
}

#[test]
fn maintainer_runbooks_cover_release_security_ci_benchmarks_and_claims() {
    let runbook = fs::read_to_string(repo_root().join("docs").join("maintainer-runbooks.md"))
        .expect("read maintainer runbooks");
    for required in [
        "## Release Checklist",
        "## Security Advisory Process",
        "## Compatibility Policy",
        "## CI Gates",
        "## Benchmark Reproduction",
        "## Claim Review",
        "## Rollback",
        "corvid release <channel>",
        "corvid upgrade check",
        "corvid claim audit",
        "docs/reference/core-semantics.md",
        "release-attestation.dsse.json",
    ] {
        assert!(runbook.contains(required), "missing {required}");
    }
}

#[test]
fn developer_production_guide_covers_backend_agent_connectors_approvals_observability() {
    let guide = fs::read_to_string(repo_root().join("docs").join("developer-production-guide.md"))
        .expect("read developer production guide");
    for required in [
        "## Backend Tutorial",
        "## Personal Executive Agent Tutorial",
        "## Connector Guide",
        "## Approval Guide",
        "## Observability Guide",
        "## Production Checklist",
        "## No-Prototype Rule",
        "corvid build",
        "corvid deploy package",
        "dangerous",
        "approval",
        "trace id",
    ] {
        assert!(guide.contains(required), "missing {required}");
    }
}

#[test]
fn personal_executive_agent_data_model_migrations_and_connectors_are_real() {
    let app = personal_executive_agent_root();
    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");

    execute_sql_dir(&conn, &app.join("migrations"), 5);

    let table_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name LIKE 'executive_%'",
            [],
            |row| row.get(0),
        )
        .expect("table count");
    assert_eq!(table_count, 12, "unexpected executive table count");

    let seed_sql = fs::read_to_string(app.join("seeds").join("demo.sql")).expect("read seed sql");
    conn.execute_batch(&seed_sql).expect("execute seed sql");

    let connector_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM executive_connector_accounts",
            [],
            |row| row.get(0),
        )
        .expect("connector rows");
    assert_eq!(connector_rows, 5, "all connector bindings must be seeded");

    let manifest_text = fs::read_to_string(app.join("connectors").join("mock_manifest.json"))
        .expect("read connector manifest");
    let manifest: Value = serde_json::from_str(&manifest_text).expect("parse connector manifest");
    let connectors = manifest["connectors"]
        .as_array()
        .expect("connector list must be an array");
    assert_eq!(connectors.len(), 5, "mock manifest connector count");
    assert!(connectors.iter().all(|connector| {
        connector["approval_required"].as_bool() == Some(true)
            && connector["replay_policy"].as_str() == Some("quarantine_writes")
    }));
}

#[test]
fn personal_executive_agent_inbox_and_draft_mocks_are_approval_gated() {
    let app = personal_executive_agent_root();
    let inbox_text =
        fs::read_to_string(app.join("mocks").join("inbox_threads.json")).expect("read inbox mock");
    let drafts_text =
        fs::read_to_string(app.join("mocks").join("draft_replies.json")).expect("read draft mock");
    let inbox: Value = serde_json::from_str(&inbox_text).expect("parse inbox mock");
    let drafts: Value = serde_json::from_str(&drafts_text).expect("parse draft mock");

    assert_eq!(inbox["mode"].as_str(), Some("mock"));
    assert_eq!(drafts["mode"].as_str(), Some("mock"));

    let threads = inbox["threads"].as_array().expect("threads array");
    let draft_items = drafts["drafts"].as_array().expect("drafts array");
    assert_eq!(threads.len(), 1);
    assert_eq!(draft_items.len(), 1);

    let thread = &threads[0];
    let draft = &draft_items[0];
    assert_eq!(thread["triage_status"].as_str(), Some("needs_draft"));
    assert_eq!(draft["thread_id"], thread["id"]);
    assert_eq!(draft["approval_label"].as_str(), Some("SendFollowUpEmail"));
    assert_eq!(draft["status"].as_str(), Some("approval_pending"));
    assert!(draft["replay_key"]
        .as_str()
        .is_some_and(|key| key.starts_with("replay:draft:")));
}

#[test]
fn personal_executive_agent_calendar_and_durable_job_mocks_are_bounded() {
    let app = personal_executive_agent_root();
    let calendar_text = fs::read_to_string(app.join("mocks").join("calendar_events.json"))
        .expect("read calendar mock");
    let jobs_text =
        fs::read_to_string(app.join("mocks").join("durable_jobs.json")).expect("read jobs mock");
    let calendar: Value = serde_json::from_str(&calendar_text).expect("parse calendar mock");
    let jobs: Value = serde_json::from_str(&jobs_text).expect("parse jobs mock");

    assert_eq!(calendar["mode"].as_str(), Some("mock"));
    let availability = calendar["availability"]
        .as_array()
        .expect("availability array");
    assert_eq!(availability.len(), 1);
    assert_eq!(
        availability[0]["approval_label"].as_str(),
        Some("ScheduleCalendarEvent")
    );
    assert!(availability[0]["confidence"]
        .as_f64()
        .is_some_and(|confidence| confidence >= 0.8));

    assert_eq!(jobs["queue"].as_str(), Some("personal_executive_agent"));
    let job_items = jobs["jobs"].as_array().expect("jobs array");
    assert_eq!(job_items.len(), 4);
    for job in job_items {
        assert!(job["replay_key"]
            .as_str()
            .is_some_and(|key| key.starts_with("executive:")));
        assert!(job["uses"].as_array().is_some_and(|uses| !uses.is_empty()));
    }
    let follow_up = job_items
        .iter()
        .find(|job| job["kind"].as_str() == Some("follow_up"))
        .expect("follow-up job");
    assert_eq!(
        follow_up["approval_label"].as_str(),
        Some("SendExecutiveFollowUp")
    );
}

#[test]
fn personal_executive_agent_external_writes_are_approval_gated_and_auditable() {
    let app = personal_executive_agent_root();
    let source = fs::read_to_string(app.join("src").join("main.cor")).expect("read source");
    let surface_text = fs::read_to_string(app.join("mocks").join("approval_surface.json"))
        .expect("read approval surface");
    let surface: Value = serde_json::from_str(&surface_text).expect("parse approval surface");
    let contracts = surface["contracts"].as_array().expect("contracts array");
    assert_eq!(contracts.len(), 5);

    for contract in contracts {
        let label = contract["label"].as_str().expect("approval label");
        let route = contract["route"].as_str().expect("approval route");
        assert_eq!(contract["audit_required"].as_bool(), Some(true));
        assert!(
            source.contains(&format!("approve {label}("))
                || source.contains(&format!("\"{label}\"")),
            "missing approve or contract for {label}"
        );
        let route_path = route
            .strip_prefix("POST ")
            .expect("approval surface route must be POST");
        assert!(
            source.contains(&format!("route POST \"{route_path}\"")),
            "missing route {route}"
        );
    }

    for dangerous_tool in [
        "send_follow_up_email",
        "edit_calendar_event",
        "edit_task_item",
        "send_chat_message",
    ] {
        assert!(
            source.contains(&format!("operation {dangerous_tool}(")) && source.contains("dangerous"),
            "missing dangerous tool contract for {dangerous_tool}"
        );
    }
}

#[test]
fn personal_executive_agent_hardening_bundle_runs_and_covers_risks() {
    let app = personal_executive_agent_root();
    let eval = app.join("evals").join("hardening_eval.cor");
    let out = Command::new(corvid_bin())
        .arg("eval")
        .arg(&eval)
        .current_dir(repo_root())
        .output()
        .expect("run hardening eval");
    assert!(
        out.status.success(),
        "hardening eval failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("1 passed, 0 failed"), "{stdout}");
    // The hardening eval's value-check count grows as the per-
    // app maturity bar adds invariants. The launch-readiness
    // contract is "at least 10 value checks pass with zero
    // failing" — not exact-equality on the count, which would
    // soft-fail every time we added a check to the eval. Parse
    // the `values: N/M passed` line and assert both bounds
    // mechanically.
    let line = stdout
        .lines()
        .find(|line| line.contains("values:") && line.contains("passed"))
        .unwrap_or_else(|| panic!("missing `values:` line in hardening eval output:\n{stdout}"));
    let counts = line
        .split("values:")
        .nth(1)
        .and_then(|tail| tail.split("passed").next())
        .and_then(|fraction| {
            let fraction = fraction.trim();
            let (passed, total) = fraction.split_once('/')?;
            Some((passed.trim().parse::<u32>().ok()?, total.trim().parse::<u32>().ok()?))
        })
        .unwrap_or_else(|| panic!("could not parse values fraction from `{line}`"));
    assert!(
        counts.0 >= 10 && counts.0 == counts.1,
        "hardening eval must pass >= 10 values with 0 failing; got {}/{}",
        counts.0,
        counts.1
    );

    // Same growth contract as the value-check count above: the
    // adversarial fixture set adds cases as new risk classes are
    // covered, so the launch-readiness floor is "at least 5
    // adversarial cases on disk" rather than exact equality. A
    // future maintainer adding a sixth case shouldn't trip this
    // assertion for the wrong reason.
    let adversarial = fs::read_dir(app.join("adversarial"))
        .expect("read adversarial dir")
        .count();
    assert!(
        adversarial >= 5,
        "expected at least five adversarial cases; got {adversarial}"
    );

    let trace = fs::read_to_string(app.join("traces").join("demo.lineage.jsonl"))
        .expect("read trace fixture");
    assert!(trace.contains("\"kind\":\"approval\""));
    assert!(trace.contains("\"redaction_policy_hash\":\"sha256:redacted\""));
    assert!(!trace.contains("DO_NOT_COMMIT_RAW_EMAIL"));

    let runbook = fs::read_to_string(app.join("ops").join("runbook.md")).expect("read runbook");
    assert!(runbook.contains("corvid deploy compose"), "the runbook says how to generate the deployment files");
}

#[test]
fn personal_knowledge_agent_ingestion_is_private_and_provenanced() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("personal_knowledge_agent");
    let source = app.join("src").join("main.cor");
    let out = Command::new(corvid_bin())
        .arg("check")
        .arg(&source)
        .current_dir(repo_root())
        .output()
        .expect("check knowledge app");
    assert!(
        out.status.success(),
        "knowledge app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");
    execute_sql_dir(&conn, &app.join("migrations"), 5);
    let seed_sql = fs::read_to_string(app.join("seeds").join("demo.sql")).expect("read seed sql");
    conn.execute_batch(&seed_sql).expect("execute seed sql");

    let table_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name LIKE 'knowledge_%'",
            [],
            |row| row.get(0),
        )
        .expect("table count");
    assert_eq!(table_count, 6);

    let local_only: i64 = conn
        .query_row("SELECT local_only FROM knowledge_embeddings", [], |row| {
            row.get(0)
        })
        .expect("local only");
    assert_eq!(local_only, 1);

    let mock_text =
        fs::read_to_string(app.join("mocks").join("files_index.json")).expect("read files mock");
    let mock: Value = serde_json::from_str(&mock_text).expect("parse files mock");
    assert_eq!(mock["mode"].as_str(), Some("mock"));
    assert_eq!(mock["privacy"]["local_only"].as_bool(), Some(true));
    assert_eq!(mock["privacy"]["raw_text_committed"].as_bool(), Some(false));
    assert!(mock["documents"][0]["provenance_id"]
        .as_str()
        .is_some_and(|id| id.starts_with("files:notes:")));
}

#[test]
fn personal_knowledge_agent_search_answers_are_grounded_and_evaluated() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("personal_knowledge_agent");
    let source = app.join("src").join("main.cor");
    let check = Command::new(corvid_bin())
        .arg("check")
        .arg(&source)
        .current_dir(repo_root())
        .output()
        .expect("check knowledge app");
    assert!(
        check.status.success(),
        "knowledge app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let eval = app.join("evals").join("search_answer_eval.cor");
    let eval_out = Command::new(corvid_bin())
        .arg("eval")
        .arg(&eval)
        .current_dir(repo_root())
        .output()
        .expect("run knowledge eval");
    assert!(
        eval_out.status.success(),
        "knowledge eval failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&eval_out.stdout),
        String::from_utf8_lossy(&eval_out.stderr)
    );
    let eval_stdout = String::from_utf8_lossy(&eval_out.stdout);
    assert!(eval_stdout.contains("values: 11/11 passed"), "{eval_stdout}");

    let search_text = fs::read_to_string(app.join("mocks").join("search_results.json"))
        .expect("read search mock");
    let search: Value = serde_json::from_str(&search_text).expect("parse search mock");
    assert_eq!(search["local_only"].as_bool(), Some(true));
    assert_eq!(search["hits"][0]["grounded"].as_bool(), Some(true));
    assert!(search["hits"][0]["citation"]["provenance_id"]
        .as_str()
        .is_some_and(|id| id.starts_with("files:notes:")));
    assert_eq!(search["answer"]["citation_count"].as_i64(), Some(1));

    let trace = fs::read_to_string(app.join("traces").join("demo.lineage.jsonl"))
        .expect("read knowledge trace");
    assert!(trace.contains("\"guarantee_id\":\"grounded-search\""));
    assert!(trace.contains("\"guarantee_id\":\"provenance-answer\""));
    assert!(!trace.contains("raw document"));
}

#[test]
fn finance_operations_agent_readonly_snapshot_is_non_advice() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("finance_operations_agent");
    let source = app.join("src").join("main.cor");
    let check = Command::new(corvid_bin())
        .arg("check")
        .arg(&source)
        .current_dir(repo_root())
        .output()
        .expect("check finance app");
    assert!(
        check.status.success(),
        "finance app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");
    execute_sql_dir(&conn, &app.join("migrations"), 5);
    let seed_sql = fs::read_to_string(app.join("seeds").join("demo.sql")).expect("read seed sql");
    conn.execute_batch(&seed_sql).expect("execute seed sql");

    let table_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name LIKE 'finance_%'",
            [],
            |row| row.get(0),
        )
        .expect("table count");
    assert_eq!(table_count, 11);

    let snapshot_text = fs::read_to_string(app.join("mocks").join("readonly_snapshot.json"))
        .expect("read finance mock");
    let snapshot: Value = serde_json::from_str(&snapshot_text).expect("parse finance mock");
    assert_eq!(snapshot["readonly"].as_bool(), Some(true));
    assert_eq!(snapshot["regulated_advice"].as_bool(), Some(false));
    assert_eq!(snapshot["accounts"].as_array().expect("accounts").len(), 1);
    assert!(snapshot["anomalies"][0]["confidence"]
        .as_f64()
        .is_some_and(|confidence| confidence >= 0.8));
}

#[test]
fn finance_operations_agent_payment_intents_are_approval_gated_and_audited() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("finance_operations_agent");
    let source = fs::read_to_string(app.join("src").join("main.cor")).expect("read finance source");
    assert!(source.contains("operation submit_payment_intent("));
    assert!(source.contains("dangerous uses payment_write"));
    assert!(source.contains("approve SubmitPaymentIntent("));
    assert!(source.contains("route POST \"/payments/intents/submit\""));

    let check = Command::new(corvid_bin())
        .arg("check")
        .arg(app.join("src").join("main.cor"))
        .current_dir(repo_root())
        .output()
        .expect("check finance app");
    assert!(
        check.status.success(),
        "finance app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let payment_text = fs::read_to_string(app.join("mocks").join("payment_intents.json"))
        .expect("read payment intents mock");
    let payment: Value = serde_json::from_str(&payment_text).expect("parse payment mock");
    assert_eq!(payment["regulated_advice"].as_bool(), Some(false));
    assert_eq!(
        payment["payment_execution"].as_str(),
        Some("approval_required")
    );
    assert_eq!(
        payment["intents"][0]["approval_label"].as_str(),
        Some("SubmitPaymentIntent")
    );
    assert_eq!(payment["audit"][0]["redacted"].as_bool(), Some(true));

    let eval = app.join("evals").join("payment_audit_eval.cor");
    let eval_out = Command::new(corvid_bin())
        .arg("eval")
        .arg(&eval)
        .current_dir(repo_root())
        .output()
        .expect("run finance eval");
    assert!(
        eval_out.status.success(),
        "finance eval failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&eval_out.stdout),
        String::from_utf8_lossy(&eval_out.stderr)
    );
}

#[test]
fn customer_support_agent_triage_and_drafts_are_policy_grounded() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("customer_support_agent");
    let check = Command::new(corvid_bin())
        .arg("check")
        .arg(app.join("src").join("main.cor"))
        .current_dir(repo_root())
        .output()
        .expect("check support app");
    assert!(
        check.status.success(),
        "support app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");
    execute_sql_dir(&conn, &app.join("migrations"), 5);
    let seed_sql = fs::read_to_string(app.join("seeds").join("demo.sql")).expect("read seed sql");
    conn.execute_batch(&seed_sql).expect("execute seed sql");

    let mock_text =
        fs::read_to_string(app.join("mocks").join("triage_reply.json")).expect("read support mock");
    let mock: Value = serde_json::from_str(&mock_text).expect("parse support mock");
    assert_eq!(mock["triage"]["grounded"].as_bool(), Some(true));
    assert_eq!(
        mock["draft"]["approval_label"].as_str(),
        Some("SendSupportReply")
    );
    assert!(mock["citation"]["provenance_id"]
        .as_str()
        .is_some_and(|id| id.starts_with("policy:")));
}

#[test]
fn customer_support_agent_approvals_sla_and_eval_dashboard_work() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("customer_support_agent");
    let source = fs::read_to_string(app.join("src").join("main.cor")).expect("read support source");
    assert!(source.contains("approve SendSupportReply("));
    assert!(source.contains("approve IssueSupportRefund("));
    assert!(source.contains("operation send_support_reply("));
    assert!(source.contains("operation issue_support_refund("));

    let check = Command::new(corvid_bin())
        .arg("check")
        .arg(app.join("src").join("main.cor"))
        .current_dir(repo_root())
        .output()
        .expect("check support app");
    assert!(
        check.status.success(),
        "support app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let mock_text = fs::read_to_string(app.join("mocks").join("approvals_sla.json"))
        .expect("read support approval mock");
    let mock: Value = serde_json::from_str(&mock_text).expect("parse support approval mock");
    assert_eq!(mock["approvals"].as_array().expect("approvals").len(), 5);
    assert_eq!(
        mock["sla_jobs"][0]["replay_key"].as_str(),
        Some("support:sla:ticket-1")
    );
    assert_eq!(mock["eval_dashboard"]["eval_passes"].as_i64(), Some(4));

    let eval_out = Command::new(corvid_bin())
        .arg("eval")
        .arg(app.join("evals").join("support_ops_eval.cor"))
        .current_dir(repo_root())
        .output()
        .expect("run support eval");
    assert!(
        eval_out.status.success(),
        "support eval failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&eval_out.stdout),
        String::from_utf8_lossy(&eval_out.stderr)
    );
}

#[test]
fn code_maintenance_agent_ingests_and_triages_ci_aware_risk() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("code_maintenance_agent");
    let check = Command::new(corvid_bin())
        .arg("check")
        .arg(app.join("src").join("main.cor"))
        .current_dir(repo_root())
        .output()
        .expect("check code app");
    assert!(
        check.status.success(),
        "code app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");
    execute_sql_dir(&conn, &app.join("migrations"), 5);
    let seed_sql = fs::read_to_string(app.join("seeds").join("demo.sql")).expect("read seed sql");
    conn.execute_batch(&seed_sql).expect("execute seed sql");

    let mock_text =
        fs::read_to_string(app.join("mocks").join("triage.json")).expect("read code mock");
    let mock: Value = serde_json::from_str(&mock_text).expect("parse code mock");
    assert_eq!(mock["ci"]["status"].as_str(), Some("failed"));
    assert_eq!(mock["risk"]["severity"].as_str(), Some("high"));
    assert!(mock["risk"]["confidence"]
        .as_f64()
        .is_some_and(|confidence| confidence >= 0.8));
}

#[test]
fn code_maintenance_agent_write_actions_require_approval() {
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("code_maintenance_agent");
    let source = fs::read_to_string(app.join("src").join("main.cor")).expect("read code source");
    assert!(source.contains("approve PostReviewComment("));
    assert!(source.contains("approve CreatePatchProposal("));
    assert!(source.contains("operation post_review_comment("));
    assert!(source.contains("operation create_patch_proposal("));

    let check = Command::new(corvid_bin())
        .arg("check")
        .arg(app.join("src").join("main.cor"))
        .current_dir(repo_root())
        .output()
        .expect("check code app");
    assert!(
        check.status.success(),
        "code app check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let mock_text =
        fs::read_to_string(app.join("mocks").join("write_plan.json")).expect("read write mock");
    let mock: Value = serde_json::from_str(&mock_text).expect("parse write mock");
    assert_eq!(mock["writes_gated"].as_bool(), Some(true));
    assert_eq!(mock["approvals"].as_array().expect("approvals").len(), 5);
    assert_eq!(mock["plan"]["approval_count"].as_i64(), Some(2));

    let eval_out = Command::new(corvid_bin())
        .arg("eval")
        .arg(app.join("evals").join("write_approval_eval.cor"))
        .current_dir(repo_root())
        .output()
        .expect("run code eval");
    assert!(
        eval_out.status.success(),
        "code eval failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&eval_out.stdout),
        String::from_utf8_lossy(&eval_out.stderr)
    );
}

#[test]
fn phase_42_apps_have_hardening_pack_artifacts() {
    let apps = [
        "shared_app_template",
        "personal_executive_agent",
        "personal_knowledge_agent",
        "finance_operations_agent",
        "customer_support_agent",
        "code_maintenance_agent",
    ];
    for app_name in apps {
        let app = repo_root().join("examples").join("backend").join(app_name);
        assert!(app.join("seeds").exists(), "{app_name} missing seeds");
        assert!(app.join("mocks").exists(), "{app_name} missing mocks");
        assert!(
            app.join("traces").exists(),
            "{app_name} missing replay traces"
        );
        assert!(
            app.join("adversarial").exists(),
            "{app_name} missing adversarial cases"
        );
        // The environment the app needs is documented by the generated
        // `.env.example`; the docs say how to generate it.
        let docs = format!(
            "{}{}",
            fs::read_to_string(app.join("README.md")).unwrap_or_default(),
            fs::read_to_string(app.join("ops").join("runbook.md")).unwrap_or_default()
        );
        assert!(docs.contains("corvid deploy"), "{app_name} says how to generate its deployment files and environment");
        assert!(
            app.join("security-model.md").exists(),
            "{app_name} missing security model"
        );
        assert!(
            app.join("ops").join("runbook.md").exists(),
            "{app_name} missing runbook"
        );
    }
}

#[test]
fn phase_42_external_trial_packet_is_ready_but_not_faked() {
    let docs = repo_root().join("docs").join("external-trials");
    let trial = fs::read_to_string(docs.join("backend-app-evaluation.md")).expect("read trial packet");
    let triage =
        fs::read_to_string(docs.join("feedback-triage-guide.md")).expect("read triage packet");
    assert!(trial.contains("Pending real external reviewer"));
    assert!(trial.contains("Do not mark 42I1 or 42I2 complete"));
    assert!(triage.contains("No external reviewer signoff has been recorded yet"));
}

#[test]
fn phase_43_market_readiness_brief_defines_launch_gates() {
    let brief = fs::read_to_string(
        repo_root()
            .join("docs")
            .join("phase-43-market-readiness.md"),
    )
    .expect("read phase 43 brief");
    for required in [
        "Launch Gates",
        "Release Channels",
        "Support Posture",
        "Security Process",
        "Beta Criteria",
        "Non-Scope",
    ] {
        assert!(brief.contains(required), "missing {required}");
    }
    assert!(brief.contains("Final claims have runnable evidence or are removed"));
}

#[test]
fn beta_program_intake_and_closure_assets_exist_but_are_not_faked() {
    let beta = fs::read_to_string(repo_root().join("docs").join("beta-program.md"))
        .expect("read beta program");
    let participant = fs::read_to_string(
        repo_root()
            .join(".github")
            .join("ISSUE_TEMPLATE")
            .join("beta-participant.yml"),
    )
    .expect("read beta participant template");
    let closure = fs::read_to_string(
        repo_root()
            .join(".github")
            .join("ISSUE_TEMPLATE")
            .join("beta-closure.yml"),
    )
    .expect("read beta closure template");

    assert!(beta.contains("20 external developers"));
    assert!(beta.contains("pending real external participants"));
    assert!(participant.contains("Do not create placeholder issues"));
    assert!(participant.contains("corvid deploy package"));
    assert!(closure.contains("code"));
    assert!(closure.contains("docs"));
    assert!(closure.contains("tests"));
    assert!(closure.contains("explicit non-scope"));
}

#[test]
fn claim_audit_inventory_is_machine_checked_and_aligned() {
    let audit = Command::new(corvid_bin())
        .arg("claim")
        .arg("audit")
        .arg("--json")
        .current_dir(repo_root())
        .output()
        .expect("run claim audit");
    assert!(
        audit.status.success(),
        "claim audit failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&audit.stdout),
        String::from_utf8_lossy(&audit.stderr)
    );
    let report: Value = serde_json::from_slice(&audit.stdout).expect("parse claim audit report");
    assert_eq!(report["finding_count"].as_u64(), Some(0));
    assert!(report["claim_count"].as_u64().is_some_and(|count| count >= 10));

    let inventory =
        fs::read_to_string(repo_root().join("docs").join("claim-inventory.md"))
            .expect("read claim inventory doc");
    assert!(inventory.contains("corvid claim audit --json"));
    assert!(inventory.contains("external beta feedback remain blocked"));
}

#[test]
fn launch_rehearsal_documents_release_artifacts_incidents_and_rollback() {
    let rehearsal = fs::read_to_string(repo_root().join("docs").join("launch-rehearsal.md"))
        .expect("read launch rehearsal");
    for required in [
        "## Smoke Commands",
        "## Generated Release Files",
        "## Incident Contacts",
        "## Rollback",
        "release-attestation.dsse.json",
        "install.sh",
        "install.ps1",
        "REPRODUCIBLE.md",
        "corvid claim audit --json",
    ] {
        assert!(rehearsal.contains(required), "missing {required}");
    }
}

#[test]
fn deploy_package_emits_dockerfile_and_oci_metadata() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("personal_executive_agent");
    let out = temp.path().join("package");
    let deploy = Command::new(corvid_bin())
        .arg("deploy")
        .arg("package")
        .arg(&app)
        .arg("--out")
        .arg(&out)
        // The app's writes go through a connector; the deploy never picks its mode.
        .args(["--connector-mode", "mock"])
        .env(
            "CORVID_DEPLOY_SIGNING_KEY",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
        )
        .current_dir(repo_root())
        .output()
        .expect("run deploy package");
    assert!(
        deploy.status.success(),
        "deploy package failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&deploy.stdout),
        String::from_utf8_lossy(&deploy.stderr)
    );

    let dockerfile = fs::read_to_string(out.join("Dockerfile")).expect("read Dockerfile");
    // Post-2026-06-04 Dockerfile shape (the first 33M trial report
    // at `docs/external-trials/cli-runtime-trial-report-2026-06-04.md`
    // surfaced the prior shape's hard-coded monorepo paths). The
    // first replacement at commit 1455b6c referenced a phantom
    // `ghcr.io/micrurus-ai/corvid` image that NO ci workflow ever
    // publishes — self-audited within the same session before any
    // reviewer hit it. Current shape downloads the GitHub Release
    // tarball that `release.yml` actually produces, extracts it
    // in a debian:bookworm-slim stage 1, then COPYs into a
    // distroless stage 2.
    assert!(
        dockerfile.contains("github.com/${CORVID_REPO}/releases/"),
        "Dockerfile must download the corvid binary from the GitHub Release \
         tarball (the infrastructure that actually exists per release.yml). \
         Earlier shapes referenced a phantom ghcr.io image (1455b6c) or hard-coded \
         monorepo paths (pre-1455b6c) and both were broken. Dockerfile:\n{dockerfile}"
    );
    assert!(
        dockerfile.contains("debian:bookworm-slim AS corvid-installer"),
        "Dockerfile should use a debian:bookworm-slim stage 1 for the install (curl + tar) \
         and a distroless stage 2 for the runtime"
    );
    assert!(
        dockerfile.contains("gcr.io/distroless/python3-debian12"),
        "Dockerfile should use a distroless runtime base"
    );
    assert!(
        dockerfile.contains("CORVID_HOME=/opt/corvid"),
        "Dockerfile must set CORVID_HOME so stdlib module resolution works inside \
         the container (the bin is at /usr/local/bin/corvid, the std/ tree at \
         /opt/corvid/std/)"
    );
    assert!(
        dockerfile.contains("HEALTHCHECK"),
        "Dockerfile should declare a HEALTHCHECK directive"
    );
    assert!(
        dockerfile.contains("personal-executive-agent"),
        "Dockerfile should reference the app by name (in labels)"
    );
    // Regression guard: NEITHER the prior monorepo-specific paths NOR
    // the phantom ghcr image may reappear. Both failure modes were
    // shipped on 2026-06-04 (the latter intra-session at commit
    // 1455b6c, then audited + fixed in the same session before any
    // reviewer hit it).
    assert!(
        !dockerfile.contains("cargo build -p corvid-cli"),
        "Dockerfile must NOT embed a Corvid monorepo build step — it ran fine \
         in the monorepo and broke every standalone app. See \
         `docs/external-trials/cli-runtime-trial-report-2026-06-04.md`."
    );
    assert!(
        !dockerfile.contains("COPY examples/backend/"),
        "Dockerfile must NOT COPY monorepo example paths — those don't exist \
         in a standalone app's working dir."
    );
    assert!(
        !dockerfile.contains("COPY std std"),
        "Dockerfile must NOT COPY a monorepo `std/` directory — std modules \
         ship inside the published corvid image, not the app's working tree."
    );
    assert!(
        !dockerfile.contains("ghcr.io/micrurus-ai/corvid"),
        "Dockerfile must NOT reference `ghcr.io/micrurus-ai/corvid` — no ci \
         workflow publishes that image. Every `docker build` would fail at the \
         `FROM` step with `manifest unknown`. The shipped shape downloads the \
         GitHub Release tarball that `release.yml` actually produces. Filed as \
         `35V2-P33-publish-container-image` if the ghcr-path is wanted back."
    );

    let metadata_text = fs::read_to_string(out.join("oci-labels.json")).expect("read oci metadata");
    let metadata: Value = serde_json::from_str(&metadata_text).expect("parse oci metadata");
    assert_eq!(metadata["image"].as_str(), Some("personal-executive-agent"));
    assert!(metadata["labels"]["org.opencontainers.image.source"]
        .as_str()
        .is_some_and(
            |source| source.ends_with("src\\main.cor") || source.ends_with("src/main.cor")
        ));
    assert!(metadata["labels"]["dev.corvid.package.source_sha256"]
        .as_str()
        .is_some_and(|digest| digest.len() == 64));

    let env_schema = fs::read_to_string(out.join("env.schema.json")).expect("read env schema");
    // The program's own needs: its Google sign-in, nothing invented.
    assert!(env_schema.contains("CORVID_OAUTH_GOOGLE_CLIENT_ID"), "{env_schema}");
    assert!(env_schema.contains("CORVID_OAUTH_GOOGLE_CLIENT_SECRET"), "{env_schema}");
    assert!(!env_schema.contains("CORVID_DATABASE_URL") && !env_schema.contains("CORVID_REQUIRE_APPROVALS"), "{env_schema}");
    let health = fs::read_to_string(out.join("health.json")).expect("read health config");
    assert!(health.contains("/healthz"));
    assert!(health.contains("/readyz"));
    let migrate = fs::read_to_string(out.join("migrate.sh")).expect("read migration runner");
    assert!(migrate.contains("declares no database"), "{migrate}");
    let startup = fs::read_to_string(out.join("startup-checks.md")).expect("read startup checks");
    assert!(startup.contains("`CORVID_OAUTH_GOOGLE_CLIENT_SECRET` is set"), "{startup}");

    let attestation =
        fs::read_to_string(out.join("build-attestation.dsse.json")).expect("read attestation");
    let envelope: Value = serde_json::from_str(&attestation).expect("parse attestation");
    assert_eq!(
        envelope["payloadType"].as_str(),
        Some("application/vnd.corvid.deploy.attestation.v1+json")
    );
    assert_eq!(
        envelope["signatures"][0]["keyid"].as_str(),
        Some("deploy-package")
    );
    let verify = fs::read_to_string(out.join("VERIFY.md")).expect("read verify docs");
    assert!(verify.contains("DSSE envelope"));
}

#[test]
fn release_command_emits_signed_artifacts_and_changelog() {
    let temp = tempfile::tempdir().expect("tempdir");
    let out = temp.path().join("release");
    let release = Command::new(corvid_bin())
        .arg("release")
        .arg("beta")
        .arg("1.0.0-beta.1")
        .arg("--out")
        .arg(&out)
        .env(
            "CORVID_RELEASE_SIGNING_KEY",
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
        )
        .current_dir(repo_root())
        .output()
        .expect("run release command");
    assert!(
        release.status.success(),
        "release failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&release.stdout),
        String::from_utf8_lossy(&release.stderr)
    );

    let manifest_text =
        fs::read_to_string(out.join("release-manifest.json")).expect("read release manifest");
    let manifest: Value = serde_json::from_str(&manifest_text).expect("parse release manifest");
    assert_eq!(manifest["schema"].as_str(), Some("corvid.release.manifest.v1"));
    assert_eq!(manifest["channel"].as_str(), Some("beta"));
    assert_eq!(manifest["version"].as_str(), Some("1.0.0-beta.1"));
    assert!(manifest["binary_sha256"]
        .as_str()
        .is_some_and(|hash| hash.len() == 64));

    let binary_name = manifest["binary"].as_str().expect("binary name");
    assert!(out.join(binary_name).is_file(), "release binary must exist");
    let checksums = fs::read_to_string(out.join("SHA256SUMS.txt")).expect("read checksums");
    assert!(checksums.contains(binary_name), "{checksums}");
    assert!(checksums.contains(manifest["binary_sha256"].as_str().unwrap()));

    let changelog = fs::read_to_string(out.join("CHANGELOG.md")).expect("read changelog");
    assert!(changelog.contains("Corvid 1.0.0-beta.1"));
    assert!(changelog.contains("corvid upgrade --check"));
    assert!(changelog.contains("corvid claim audit"));
    for artifact in [
        "install.sh",
        "install.ps1",
        "REPRODUCIBLE.md",
        "DEMO.md",
        "INCIDENT_CONTACTS.md",
        "ROLLBACK.md",
    ] {
        assert!(out.join(artifact).is_file(), "missing {artifact}");
    }
    let reproducible =
        fs::read_to_string(out.join("REPRODUCIBLE.md")).expect("read reproducible notes");
    assert!(reproducible.contains("sha256sum -c SHA256SUMS.txt"));
    let demo = fs::read_to_string(out.join("DEMO.md")).expect("read demo script");
    assert!(demo.contains("personal_executive_agent"));
    assert!(demo.contains("corvid claim audit --json"));

    let attestation_text = fs::read_to_string(out.join("release-attestation.dsse.json"))
        .expect("read release attestation");
    let attestation: Value =
        serde_json::from_str(&attestation_text).expect("parse release attestation");
    assert_eq!(
        attestation["payloadType"].as_str(),
        Some("application/vnd.corvid.release.manifest.v1+json")
    );
    assert_eq!(attestation["signatures"][0]["keyid"].as_str(), Some("release-channel"));
}

#[test]
fn upgrade_command_reports_and_applies_source_stdlib_migrations() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source = temp.path().join("legacy.cor");
    fs::write(
        &source,
        "pub extern \"c\"\r\nagent classify() -> String:\r\n    # std.cache.get_or_create(\r\n    return std.llm.complete(\"std.llm.complete(example)\")\r\n",
    )
    .expect("write legacy source");

    let check = Command::new(corvid_bin())
        .arg("upgrade")
        .arg("check")
        .arg(&source)
        .arg("--json")
        .current_dir(repo_root())
        .output()
        .expect("run upgrade check");
    assert!(
        !check.status.success(),
        "upgrade check should fail when migrations are pending"
    );
    let findings: Value =
        serde_json::from_slice(&check.stdout).expect("parse upgrade check findings");
    let findings = findings.as_array().expect("findings array");
    // The two migrations, and a third finding: the file does not compile
    // as it stands (the split export, the legacy call), so what will stop
    // compiling in it cannot be listed in full, and the check says so.
    assert_eq!(findings.len(), 3);
    assert!(findings.iter().any(|finding| finding["rule_id"].as_str() == Some("unchecked.errors")));
    assert!(findings.iter().any(|finding| {
        finding["rule_id"].as_str() == Some("syntax.pub_extern_agent_single_line")
    }));
    assert!(findings
        .iter()
        .any(|finding| finding["rule_id"].as_str() == Some("stdlib.llm_complete_to_agent_run")));

    let apply = Command::new(corvid_bin())
        .arg("upgrade")
        .arg("apply")
        .arg(&source)
        .arg("--json")
        .current_dir(repo_root())
        .output()
        .expect("run upgrade apply");
    assert!(
        apply.status.code() == Some(1),
        "manual migration should remain:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&apply.stdout),
        String::from_utf8_lossy(&apply.stderr)
    );
    let rewritten = fs::read_to_string(&source).expect("read rewritten source");
    assert!(rewritten.contains("pub extern \"c\" agent classify"));
    assert!(rewritten.contains("std.llm.complete(\"std.llm.complete(example)\")"));
    let findings: Value = serde_json::from_slice(&apply.stdout).expect("parse apply report");
    let manual = findings
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["kind"] == "stdlib")
        .unwrap();
    assert!(manual["replacement"].is_null());
    assert_eq!(manual["occurrences"], 1);

    // The developer ports the legacy call. Its literal and comment stay untouched.
    let ported = rewritten.replace(
        "std.llm.complete(\"std.llm.complete(example)\")",
        "\"std.llm.complete(example)\"",
    );
    fs::write(&source, &ported).unwrap();

    let clean = Command::new(corvid_bin())
        .arg("upgrade")
        .arg("check")
        .arg(&source)
        .arg("--json")
        .current_dir(repo_root())
        .output()
        .expect("run clean upgrade check");
    assert!(clean.status.success());
    let clean_findings: Value =
        serde_json::from_slice(&clean.stdout).expect("parse clean findings");
    assert_eq!(clean_findings.as_array().expect("clean array").len(), 0);
}

#[test]
fn upgrade_apply_preserves_earlier_files_on_invalid_metadata() {
    let dir = tempfile::tempdir().expect("create project");
    let trace = dir.path().join("a.json");
    let original = r#"{"schema":"corvid.trace.v0"}"#;
    fs::write(&trace, original).unwrap();
    fs::write(dir.path().join("z.json"), "{").unwrap();
    let output = Command::new(corvid_bin())
        .args(["upgrade", "apply"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(trace).unwrap(), original);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn upgrade_command_migrates_schema_trace_and_connector_json() {
    let temp = tempfile::tempdir().expect("tempdir");
    let schema = temp.path().join("migration-state.json");
    let trace = temp.path().join("trace.json");
    let connector = temp.path().join("connector.json");
    fs::write(&schema, "{\"schema\":\"corvid.migration_state.v0\"}\n")
        .expect("write schema json");
    let original_trace = "{\r\n  \"schema\" : \"corvid.trace.v0\",\r\n  \"payload\":{\"schema\":\"corvid.trace.v0\"}\r\n}\r\n";
    fs::write(&trace, original_trace).expect("write trace json");
    fs::write(&connector, "{\"manifest_version\":\"0.1\"}\n")
        .expect("write connector json");

    let check = Command::new(corvid_bin())
        .arg("upgrade")
        .arg("check")
        .arg(temp.path())
        .arg("--json")
        .current_dir(repo_root())
        .output()
        .expect("run upgrade check");
    assert!(!check.status.success());
    let findings: Value =
        serde_json::from_slice(&check.stdout).expect("parse schema upgrade findings");
    let findings = findings.as_array().expect("findings array");
    assert_eq!(findings.len(), 3);
    for rule in [
        "schema.migration_state_v1",
        "trace.format_v1",
        "connector.manifest_v1",
    ] {
        assert!(
            findings
                .iter()
                .any(|finding| finding["rule_id"].as_str() == Some(rule)),
            "missing {rule}"
        );
    }

    let apply = Command::new(corvid_bin())
        .arg("upgrade")
        .arg("apply")
        .arg(temp.path())
        .arg("--json")
        .current_dir(repo_root())
        .output()
        .expect("run upgrade apply");
    assert!(
        apply.status.success(),
        "upgrade apply failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&apply.stdout),
        String::from_utf8_lossy(&apply.stderr)
    );

    assert!(fs::read_to_string(schema)
        .expect("read schema")
        .contains("corvid.migration_state.v1"));
    assert_eq!(
        fs::read_to_string(trace).expect("read trace"),
        original_trace.replacen("corvid.trace.v0", "corvid.trace.v1", 1)
    );
    assert!(fs::read_to_string(connector)
        .expect("read connector")
        .contains("\"manifest_version\":\"1.0\""));
}

#[test]
fn deploy_compose_emits_reference_app_manifest() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("personal_executive_agent");
    let out = temp.path().join("compose");
    let deploy = Command::new(corvid_bin())
        .arg("deploy")
        .arg("compose")
        .arg(&app)
        .arg("--out")
        .arg(&out)
        // The app's writes go through a connector; the deploy never picks its mode.
        .args(["--connector-mode", "mock"])
        .current_dir(repo_root())
        .output()
        .expect("run deploy compose");
    assert!(
        deploy.status.success(),
        "deploy compose failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&deploy.stdout),
        String::from_utf8_lossy(&deploy.stderr)
    );
    let compose =
        fs::read_to_string(out.join("docker-compose.yml")).expect("read compose manifest");
    assert!(compose.contains("personal-executive-agent"));
    assert!(compose.contains("CORVID_OAUTH_GOOGLE_CLIENT_ID: ${CORVID_OAUTH_GOOGLE_CLIENT_ID:?"), "{compose}");
    assert!(!compose.contains("CORVID_CONNECTOR_MODE") && !compose.contains("CORVID_REQUIRE_APPROVALS"), "{compose}");
    assert!(compose.contains("healthcheck"));
    let env = fs::read_to_string(out.join(".env.example")).expect("read compose env");
    assert!(env.contains("CORVID_OAUTH_GOOGLE_CLIENT_SECRET="), "{env}");
    assert!(!env.contains("mock"), "{env}");
}

#[test]
fn deploy_paas_emits_single_service_manifests() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("personal_executive_agent");
    let out = temp.path().join("paas");
    let deploy = Command::new(corvid_bin())
        .arg("deploy")
        .arg("paas")
        .arg(&app)
        .arg("--out")
        .arg(&out)
        // The app's writes go through a connector; the deploy never picks its mode.
        .args(["--connector-mode", "mock"])
        .current_dir(repo_root())
        .output()
        .expect("run deploy paas");
    assert!(
        deploy.status.success(),
        "deploy paas failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&deploy.stdout),
        String::from_utf8_lossy(&deploy.stderr)
    );
    let fly = fs::read_to_string(out.join("fly.toml")).expect("read fly manifest");
    assert!(fly.contains("personal-executive-agent"));
    assert!(fly.contains("path = \"/healthz\""));
    let render = fs::read_to_string(out.join("render.yaml")).expect("read render manifest");
    assert!(render.contains("healthCheckPath: /healthz"));
    assert!(render.contains("- key: CORVID_OAUTH_GOOGLE_CLIENT_ID
        sync: false"), "{render}");
    assert!(!render.contains("CORVID_CONNECTOR_MODE") && !fly.contains("CORVID_CONNECTOR_MODE"), "{render}{fly}");
    let secrets = fs::read_to_string(out.join("secrets.example")).expect("read secrets template");
    assert!(secrets.contains("CORVID_OAUTH_GOOGLE_CLIENT_SECRET="), "{secrets}");
    assert!(!secrets.contains("CORVID_DATABASE_URL"), "{secrets}");
}

#[test]
fn deploy_k8s_and_systemd_emit_operable_manifests() {
    let temp = tempfile::tempdir().expect("tempdir");
    let app = repo_root()
        .join("examples")
        .join("backend")
        .join("personal_executive_agent");

    let k8s_out = temp.path().join("k8s");
    let k8s = Command::new(corvid_bin())
        .arg("deploy")
        .arg("k8s")
        .arg(&app)
        .arg("--out")
        .arg(&k8s_out)
        // The app's writes go through a connector; the deploy never picks its mode.
        .args(["--connector-mode", "mock"])
        .current_dir(repo_root())
        .output()
        .expect("run deploy k8s");
    assert!(
        k8s.status.success(),
        "deploy k8s failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&k8s.stdout),
        String::from_utf8_lossy(&k8s.stderr)
    );
    let k8s_yaml = fs::read_to_string(k8s_out.join("deployment.yaml")).expect("read k8s yaml");
    assert!(k8s_yaml.contains("kind: Deployment"));
    assert!(k8s_yaml.contains("readinessProbe"));
    assert!(k8s_yaml.contains("path: /healthz"));
    assert!(k8s_yaml.contains("name: personal-executive-agent-secrets
                  key: CORVID_OAUTH_GOOGLE_CLIENT_SECRET"), "{k8s_yaml}");
    assert!(!k8s_yaml.contains("ConfigMap") && !k8s_yaml.contains("CORVID_CONNECTOR_MODE"), "{k8s_yaml}");

    let systemd_out = temp.path().join("systemd");
    let systemd = Command::new(corvid_bin())
        .arg("deploy")
        .arg("systemd")
        .arg(&app)
        .arg("--out")
        .arg(&systemd_out)
        // The app's writes go through a connector; the deploy never picks its mode.
        .args(["--connector-mode", "mock"])
        .current_dir(repo_root())
        .output()
        .expect("run deploy systemd");
    assert!(
        systemd.status.success(),
        "deploy systemd failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&systemd.stdout),
        String::from_utf8_lossy(&systemd.stderr)
    );
    let service = fs::read_to_string(systemd_out.join("personal-executive-agent.service"))
        .expect("read systemd service");
    assert!(service
        .contains("ExecStart=/usr/local/bin/corvid serve src/main.cor --listen 0.0.0.0:8000"));
    assert!(service.contains("Restart=on-failure"));
    assert!(service.contains("EnvironmentFile=/etc/personal-executive-agent/personal-executive-agent.env"), "{service}");
    assert!(!service.contains("CORVID_CONNECTOR_MODE"), "{service}");
    let env_example = fs::read_to_string(systemd_out.join("personal-executive-agent.env.example")).expect("read systemd env example");
    assert!(env_example.contains("CORVID_OAUTH_GOOGLE_CLIENT_ID="), "{env_example}");
    assert!(systemd_out
        .join("personal-executive-agent.sysusers")
        .exists());
    assert!(systemd_out
        .join("personal-executive-agent.tmpfiles")
        .exists());
}

/// Every reference app's adversarial program fails to compile with the
/// exact diagnostic code its `Expected:` line promises. Before, the
/// fixtures were only counted, so one could compile cleanly or promise the
/// wrong code (`ungated_share.cor` named `E0202`; the compiler answers
/// `E0101`) and nothing noticed.
#[test]
fn every_adversarial_program_is_refused_with_the_code_it_promises() {
    let backend = repo_root().join("examples").join("backend");
    let mut checked = 0;
    let mut wrong = Vec::new();
    for app in fs::read_dir(&backend).unwrap().flatten() {
        let Ok(cases) = fs::read_dir(app.path().join("adversarial")) else { continue };
        for case in cases.flatten().map(|entry| entry.path()) {
            if case.extension().is_none_or(|ext| ext != "cor") {
                continue;
            }
            let shown = case.strip_prefix(repo_root()).unwrap_or(&case).display().to_string();
            let source = fs::read_to_string(&case).unwrap();
            let promised: Vec<&str> = source
                .lines()
                .skip_while(|line| !line.contains("Expected:"))
                .take_while(|line| line.starts_with('#'))
                .flat_map(|line| line.split(|c: char| !c.is_ascii_alphanumeric()))
                .filter(|word| word.len() == 5 && word.starts_with('E') && word[1..].chars().all(|c| c.is_ascii_digit()))
                .collect();
            let [code] = promised.as_slice() else {
                wrong.push(format!("{shown}: names {} codes in its `Expected:` line; name exactly one", promised.len()));
                continue;
            };
            let out = Command::new(corvid_bin()).arg("check").arg(&case).output().unwrap();
            let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            if out.status.success() {
                wrong.push(format!("{shown}: compiled; it must be refused with {code}"));
            } else if !text.contains(&format!("[{code}]")) {
                wrong.push(format!("{shown}: refused, but not with {code}:\n{text}"));
            }
            checked += 1;
        }
    }
    assert!(checked >= 20, "the reference apps' adversarial programs were found ({checked})");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
