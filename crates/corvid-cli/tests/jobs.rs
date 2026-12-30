use std::path::PathBuf;
use std::process::Command;

use rusqlite::Connection;

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

#[test]
fn jobs_enqueue_and_run_one_persist_state() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let enqueue = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "daily_brief",
            "--payload",
            "{\"user\":\"u1\"}",
            "--input-schema",
            "DailyBriefInput",
            "--max-retries",
            "2",
            "--budget-usd",
            "0.50",
            "--effect-summary",
            "llm+db",
            "--replay-key",
            "replay:daily:u1",
        ])
        .output()
        .expect("run jobs enqueue");
    assert!(
        enqueue.status.success(),
        "enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&enqueue.stdout),
        String::from_utf8_lossy(&enqueue.stderr)
    );
    let stdout = String::from_utf8_lossy(&enqueue.stdout);
    assert!(stdout.contains("corvid jobs enqueue"), "{stdout}");
    assert!(stdout.contains("task: daily_brief"), "{stdout}");
    assert!(stdout.contains("input_schema: DailyBriefInput"), "{stdout}");
    assert!(stdout.contains("status: pending"), "{stdout}");
    assert!(stdout.contains("effect_summary: llm+db"), "{stdout}");

    let run = Command::new(corvid_bin())
        .args([
            "jobs",
            "run-one",
            "--state",
            state.to_str().unwrap(),
            "--output-kind",
            "DailyBriefOutput",
            "--output-fingerprint",
            "sha256:daily-output",
        ])
        .output()
        .expect("run jobs run-one");
    assert!(
        run.status.success(),
        "run-one failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("corvid jobs run-one"), "{stdout}");
    assert!(stdout.contains("task: daily_brief"), "{stdout}");
    assert!(stdout.contains("status: succeeded"), "{stdout}");
    assert!(stdout.contains("attempts: 1"), "{stdout}");
    assert!(stdout.contains("output_kind: DailyBriefOutput"), "{stdout}");
    assert!(
        stdout.contains("output_fingerprint: sha256:daily-output"),
        "{stdout}"
    );
}

/// A payload typed at the terminal that gives a key two values is refused
/// by the key, and nothing is stored: the job would have run with the last.
#[test]
fn a_payload_that_gives_a_key_twice_is_not_enqueued() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");
    let enqueue = Command::new(corvid_bin())
        .args(["jobs", "enqueue", "--state", state.to_str().unwrap(), "--task", "digest", "--payload", r#"{"to":{"team":"eng","team":"all"}}"#])
        .output()
        .expect("run jobs enqueue");
    let stderr = String::from_utf8_lossy(&enqueue.stderr);
    assert_eq!(enqueue.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("the jobs payload gives a key more than one value: `to.team`: Give one value here."), "{stderr}");
    assert!(!state.exists(), "nothing is stored");
}

#[test]
fn jobs_delay_persists_and_skips_until_ready() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let delayed = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "scheduled_digest",
            "--payload",
            "{\"team\":\"eng\"}",
            "--delay-ms",
            "60000",
        ])
        .output()
        .expect("run delayed jobs enqueue");
    assert!(
        delayed.status.success(),
        "delayed enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&delayed.stdout),
        String::from_utf8_lossy(&delayed.stderr)
    );
    let stdout = String::from_utf8_lossy(&delayed.stdout);
    assert!(stdout.contains("task: scheduled_digest"), "{stdout}");
    assert!(stdout.contains("next_run_ms: "), "{stdout}");

    let skipped = Command::new(corvid_bin())
        .args(["jobs", "run-one", "--state", state.to_str().unwrap()])
        .output()
        .expect("run jobs run-one before delay");
    assert!(
        skipped.status.success(),
        "run-one failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&skipped.stdout),
        String::from_utf8_lossy(&skipped.stderr)
    );
    let stdout = String::from_utf8_lossy(&skipped.stdout);
    assert!(stdout.contains("job: none"), "{stdout}");

    let immediate = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "immediate_digest",
        ])
        .output()
        .expect("run immediate jobs enqueue");
    assert!(
        immediate.status.success(),
        "immediate enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&immediate.stdout),
        String::from_utf8_lossy(&immediate.stderr)
    );

    let run = Command::new(corvid_bin())
        .args(["jobs", "run-one", "--state", state.to_str().unwrap()])
        .output()
        .expect("run jobs run-one after immediate enqueue");
    assert!(
        run.status.success(),
        "run-one failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("task: immediate_digest"), "{stdout}");
    assert!(!stdout.contains("task: scheduled_digest"), "{stdout}");
}

#[test]
fn jobs_schedule_recovers_missed_fire_after_restart() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let add = Command::new(corvid_bin())
        .args([
            "jobs",
            "schedule",
            "add",
            "--state",
            state.to_str().unwrap(),
            "--id",
            "daily_brief",
            "--cron",
            "* * * * *",
            "--zone",
            "UTC",
            "--task",
            "daily_brief",
            "--payload",
            "{\"user\":\"u1\"}",
            "--effect-summary",
            "llm+email",
            "--replay-key-prefix",
            "schedule:daily_brief",
        ])
        .output()
        .expect("run jobs schedule add");
    assert!(
        add.status.success(),
        "schedule add failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&add.stdout),
        String::from_utf8_lossy(&add.stderr)
    );

    let conn = Connection::open(&state).expect("open schedule db");
    let now = corvid_runtime::tracing::now_ms();
    conn.execute(
        "update queue_schedules set last_checked_ms = ?1, last_fire_ms = null where id = 'daily_brief'",
        [now.saturating_sub(5 * 60_000) as i64],
    )
    .expect("rewind schedule cursor");
    drop(conn);

    let recover = Command::new(corvid_bin())
        .args([
            "jobs",
            "schedule",
            "recover",
            "--state",
            state.to_str().unwrap(),
            "--max-missed-per-schedule",
            "8",
        ])
        .output()
        .expect("run jobs schedule recover");
    assert!(
        recover.status.success(),
        "schedule recover failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&recover.stdout),
        String::from_utf8_lossy(&recover.stderr)
    );
    let stdout = String::from_utf8_lossy(&recover.stdout);
    assert!(stdout.contains("corvid jobs schedule recover"), "{stdout}");
    assert!(stdout.contains("scanned: 1"), "{stdout}");
    assert!(stdout.contains("enqueued: 1"), "{stdout}");
    assert!(
        stdout.contains("recovery: schedule:daily_brief"),
        "{stdout}"
    );

    let run = Command::new(corvid_bin())
        .args(["jobs", "run-one", "--state", state.to_str().unwrap()])
        .output()
        .expect("run recovered job");
    assert!(
        run.status.success(),
        "run-one failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("task: daily_brief"), "{stdout}");
    assert!(
        stdout.contains("replay_key: schedule:daily_brief:"),
        "{stdout}"
    );
}

#[test]
fn jobs_limit_cli_persists_concurrency_limits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let set = Command::new(corvid_bin())
        .args([
            "jobs",
            "limit",
            "set",
            "--state",
            state.to_str().unwrap(),
            "--scope",
            "task",
            "--task",
            "email",
            "--max-leased",
            "2",
        ])
        .output()
        .expect("run jobs limit set");
    assert!(
        set.status.success(),
        "limit set failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&set.stdout),
        String::from_utf8_lossy(&set.stderr)
    );
    let stdout = String::from_utf8_lossy(&set.stdout);
    assert!(stdout.contains("corvid jobs limit set"), "{stdout}");
    assert!(stdout.contains("scope: task:email"), "{stdout}");
    assert!(stdout.contains("max_leased: 2"), "{stdout}");

    let list = Command::new(corvid_bin())
        .args(["jobs", "limit", "list", "--state", state.to_str().unwrap()])
        .output()
        .expect("run jobs limit list");
    assert!(
        list.status.success(),
        "limit list failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&list.stdout),
        String::from_utf8_lossy(&list.stderr)
    );
    let stdout = String::from_utf8_lossy(&list.stdout);
    assert!(stdout.contains("limit_count: 1"), "{stdout}");
    assert!(
        stdout.contains("limit: scope:task:email max_leased:2"),
        "{stdout}"
    );
}

#[test]
fn jobs_idempotency_key_collapses_duplicate_enqueue() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    for payload in [
        "{\"invoice\":\"i1\"}",
        "{\"invoice\":\"i1\",\"changed\":true}",
    ] {
        let enqueue = Command::new(corvid_bin())
            .args([
                "jobs",
                "enqueue",
                "--state",
                state.to_str().unwrap(),
                "--task",
                "charge_card",
                "--payload",
                payload,
                "--idempotency-key",
                "charge:i1",
            ])
            .output()
            .expect("run idempotent enqueue");
        assert!(
            enqueue.status.success(),
            "enqueue failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&enqueue.stdout),
            String::from_utf8_lossy(&enqueue.stderr)
        );
        let stdout = String::from_utf8_lossy(&enqueue.stdout);
        assert!(stdout.contains("job: job_1"), "{stdout}");
        assert!(stdout.contains("idempotency_key: charge:i1"), "{stdout}");
    }

    let conn = Connection::open(&state).expect("open jobs db");
    let count: i64 = conn
        .query_row("select count(*) from queue_jobs", [], |row| row.get(0))
        .expect("count jobs");
    assert_eq!(count, 1);
}

#[test]
fn jobs_loop_limits_stop_over_budget_agent_jobs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let enqueue = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "daily_brief_agent",
            "--payload",
            "{\"user\":\"u1\"}",
            "--budget-usd",
            "0.20",
            "--effect-summary",
            "llm+tools",
            "--replay-key",
            "replay:brief:u1",
        ])
        .output()
        .expect("run jobs enqueue");
    assert!(
        enqueue.status.success(),
        "enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&enqueue.stdout),
        String::from_utf8_lossy(&enqueue.stderr)
    );

    let limits = Command::new(corvid_bin())
        .args([
            "jobs",
            "loop",
            "limits",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--max-steps",
            "2",
            "--max-wall-ms",
            "1000",
            "--max-spend-usd",
            "0.20",
            "--max-tool-calls",
            "1",
        ])
        .output()
        .expect("set loop limits");
    assert!(
        limits.status.success(),
        "limits failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&limits.stdout),
        String::from_utf8_lossy(&limits.stderr)
    );
    let stdout = String::from_utf8_lossy(&limits.stdout);
    assert!(stdout.contains("corvid jobs loop limits"), "{stdout}");
    assert!(stdout.contains("max_steps: 2"), "{stdout}");
    assert!(stdout.contains("max_spend_usd: 0.200000"), "{stdout}");

    let within = Command::new(corvid_bin())
        .args([
            "jobs",
            "loop",
            "record",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--steps",
            "1",
            "--wall-ms",
            "300",
            "--spend-usd",
            "0.05",
            "--tool-calls",
            "1",
            "--actor",
            "worker-a",
        ])
        .output()
        .expect("record loop usage");
    assert!(
        within.status.success(),
        "record within failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&within.stdout),
        String::from_utf8_lossy(&within.stderr)
    );
    let stdout = String::from_utf8_lossy(&within.stdout);
    assert!(stdout.contains("violated_bound_count: 0"), "{stdout}");
    assert!(stdout.contains("status: pending"), "{stdout}");

    let exceeded = Command::new(corvid_bin())
        .args([
            "jobs",
            "loop",
            "record",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--steps",
            "2",
            "--wall-ms",
            "800",
            "--spend-usd",
            "0.16",
            "--tool-calls",
            "1",
            "--actor",
            "worker-a",
        ])
        .output()
        .expect("record over-budget usage");
    assert!(
        exceeded.status.success(),
        "record exceeded failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&exceeded.stdout),
        String::from_utf8_lossy(&exceeded.stderr)
    );
    let stdout = String::from_utf8_lossy(&exceeded.stdout);
    assert!(stdout.contains("violated_bound_count: 4"), "{stdout}");
    assert!(stdout.contains("violated_bound: max_steps:3>2"), "{stdout}");
    assert!(stdout.contains("violated_bound: max_wall_ms:1100>1000"), "{stdout}");
    assert!(stdout.contains("violated_bound: max_spend_usd:0.210000>0.200000"), "{stdout}");
    assert!(stdout.contains("violated_bound: max_tool_calls:2>1"), "{stdout}");
    assert!(stdout.contains("status: loop_budget_exceeded"), "{stdout}");
    assert!(stdout.contains("failure_kind: loop_bound_exceeded"), "{stdout}");

    let audit = Command::new(corvid_bin())
        .args([
            "jobs",
            "approval",
            "audit",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("audit loop violation");
    assert!(
        audit.status.success(),
        "audit failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&audit.stdout),
        String::from_utf8_lossy(&audit.stderr)
    );
    let stdout = String::from_utf8_lossy(&audit.stdout);
    assert!(stdout.contains("event_kind: loop_bound_exceeded"), "{stdout}");
    assert!(stdout.contains("status_after: loop_budget_exceeded"), "{stdout}");

    let conn = Connection::open(&state).expect("open jobs db");
    let status: String = conn
        .query_row("select status from queue_jobs where id = 'job_1'", [], |row| row.get(0))
        .expect("read status");
    assert_eq!(status, "loop_budget_exceeded");
}

#[test]
fn jobs_loop_stall_policy_escalates_with_audit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let enqueue = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "daily_brief_agent",
            "--payload",
            "{\"user\":\"u1\"}",
        ])
        .output()
        .expect("run jobs enqueue");
    assert!(
        enqueue.status.success(),
        "enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&enqueue.stdout),
        String::from_utf8_lossy(&enqueue.stderr)
    );

    let heartbeat = Command::new(corvid_bin())
        .args([
            "jobs",
            "loop",
            "heartbeat",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--actor",
            "worker-a",
            "--message",
            "planning",
        ])
        .output()
        .expect("record heartbeat");
    assert!(
        heartbeat.status.success(),
        "heartbeat failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&heartbeat.stdout),
        String::from_utf8_lossy(&heartbeat.stderr)
    );
    let stdout = String::from_utf8_lossy(&heartbeat.stdout);
    assert!(stdout.contains("corvid jobs loop heartbeat"), "{stdout}");
    assert!(stdout.contains("actor: worker-a"), "{stdout}");

    let policy = Command::new(corvid_bin())
        .args([
            "jobs",
            "loop",
            "stall-policy",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--stall-after-ms",
            "1",
            "--action",
            "escalate",
        ])
        .output()
        .expect("set stall policy");
    assert!(
        policy.status.success(),
        "stall policy failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&policy.stdout),
        String::from_utf8_lossy(&policy.stderr)
    );

    std::thread::sleep(std::time::Duration::from_millis(5));
    let check = Command::new(corvid_bin())
        .args([
            "jobs",
            "loop",
            "check-stall",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--actor",
            "watchdog",
        ])
        .output()
        .expect("check stall");
    assert!(
        check.status.success(),
        "check stall failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
    let stdout = String::from_utf8_lossy(&check.stdout);
    assert!(stdout.contains("stalled: true"), "{stdout}");
    assert!(stdout.contains("action_taken: escalate"), "{stdout}");
    assert!(stdout.contains("status: loop_stall_escalated"), "{stdout}");
    assert!(stdout.contains("failure_kind: loop_stalled"), "{stdout}");

    let audit = Command::new(corvid_bin())
        .args([
            "jobs",
            "approval",
            "audit",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("audit stall");
    assert!(
        audit.status.success(),
        "audit failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&audit.stdout),
        String::from_utf8_lossy(&audit.stderr)
    );
    let stdout = String::from_utf8_lossy(&audit.stdout);
    assert!(stdout.contains("event_kind: loop_stalled_escalate"), "{stdout}");
    assert!(stdout.contains("status_after: loop_stall_escalated"), "{stdout}");
}

#[test]
fn jobs_ops_pause_drain_inspect_retry_cancel_and_export_trace() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");
    let trace = dir.path().join("job_trace.json");

    let enqueue = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "ops_job",
            "--payload",
            "{\"safe\":true}",
            "--replay-key",
            "replay:ops",
        ])
        .output()
        .expect("enqueue");
    assert!(enqueue.status.success());

    let pause = Command::new(corvid_bin())
        .args([
            "jobs",
            "pause",
            "--state",
            state.to_str().unwrap(),
            "--reason",
            "maintenance",
        ])
        .output()
        .expect("pause");
    assert!(pause.status.success());
    let run = Command::new(corvid_bin())
        .args(["jobs", "run-one", "--state", state.to_str().unwrap()])
        .output()
        .expect("run paused");
    assert!(run.status.success());
    assert!(String::from_utf8_lossy(&run.stdout).contains("job: none"));

    let resume = Command::new(corvid_bin())
        .args(["jobs", "resume", "--state", state.to_str().unwrap()])
        .output()
        .expect("resume");
    assert!(resume.status.success());

    let drain_job = Command::new(corvid_bin())
        .args([
            "jobs",
            "wait-approval",
            "--state",
            state.to_str().unwrap(),
            "--worker-id",
            "worker-a",
            "--approval-id",
            "approval:ops",
            "--approval-expires-ms",
            "4102444800000",
            "--approval-reason",
            "ops check",
        ])
        .output()
        .expect("move to approval wait");
    assert!(drain_job.status.success());

    let inspect = Command::new(corvid_bin())
        .args([
            "jobs",
            "inspect",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("inspect");
    assert!(inspect.status.success());
    let stdout = String::from_utf8_lossy(&inspect.stdout);
    assert!(stdout.contains("corvid jobs inspect"), "{stdout}");
    assert!(stdout.contains("status: approval_wait"), "{stdout}");

    let cancel = Command::new(corvid_bin())
        .args([
            "jobs",
            "cancel",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("cancel");
    assert!(cancel.status.success());
    assert!(String::from_utf8_lossy(&cancel.stdout).contains("status: canceled"));

    let retry = Command::new(corvid_bin())
        .args([
            "jobs",
            "retry",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("retry");
    assert!(retry.status.success());
    assert!(String::from_utf8_lossy(&retry.stdout).contains("status: pending"));

    let export = Command::new(corvid_bin())
        .args([
            "jobs",
            "export-trace",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--out",
            trace.to_str().unwrap(),
        ])
        .output()
        .expect("export trace");
    assert!(export.status.success());
    let exported = std::fs::read_to_string(&trace).expect("read exported trace");
    assert!(exported.contains("\"schema\": \"corvid.jobs.trace.v1\""));
    assert!(exported.contains("\"replay_key\": \"replay:ops\""));

    let drain = Command::new(corvid_bin())
        .args([
            "jobs",
            "drain",
            "--state",
            state.to_str().unwrap(),
            "--reason",
            "deploy",
        ])
        .output()
        .expect("drain");
    assert!(drain.status.success());
    let stdout = String::from_utf8_lossy(&drain.stdout);
    assert!(stdout.contains("paused: true"), "{stdout}");
    assert!(stdout.contains("released_leases:"), "{stdout}");
}

#[test]
fn jobs_checkpoint_cli_records_agent_tool_and_partial_outputs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let enqueue = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "agent_run",
            "--payload",
            "{\"goal\":\"brief\"}",
        ])
        .output()
        .expect("run jobs enqueue");
    assert!(
        enqueue.status.success(),
        "enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&enqueue.stdout),
        String::from_utf8_lossy(&enqueue.stderr)
    );

    for (kind, label, payload) in [
        ("agent-step", "plan", "{\"step\":1}"),
        ("tool-result", "gmail.search", "{\"result_count\":3}"),
        ("partial-output", "draft", "{\"chars\":120}"),
    ] {
        let checkpoint = Command::new(corvid_bin())
            .args([
                "jobs",
                "checkpoint",
                "add",
                "--state",
                state.to_str().unwrap(),
                "--job",
                "job_1",
                "--kind",
                kind,
                "--label",
                label,
                "--payload",
                payload,
                "--payload-fingerprint",
                "sha256:redacted",
            ])
            .output()
            .expect("run checkpoint add");
        assert!(
            checkpoint.status.success(),
            "checkpoint failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&checkpoint.stdout),
            String::from_utf8_lossy(&checkpoint.stderr)
        );
    }

    let list = Command::new(corvid_bin())
        .args([
            "jobs",
            "checkpoint",
            "list",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("run checkpoint list");
    assert!(
        list.status.success(),
        "checkpoint list failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&list.stdout),
        String::from_utf8_lossy(&list.stderr)
    );
    let stdout = String::from_utf8_lossy(&list.stdout);
    assert!(stdout.contains("checkpoint_count: 3"), "{stdout}");
    assert!(stdout.contains("kind: agent_step"), "{stdout}");
    assert!(stdout.contains("kind: tool_result"), "{stdout}");
    assert!(stdout.contains("kind: partial_output"), "{stdout}");
    assert!(stdout.contains("label: gmail.search"), "{stdout}");

    let resume = Command::new(corvid_bin())
        .args([
            "jobs",
            "checkpoint",
            "resume",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("run checkpoint resume");
    assert!(
        resume.status.success(),
        "checkpoint resume failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&resume.stdout),
        String::from_utf8_lossy(&resume.stderr)
    );
    let stdout = String::from_utf8_lossy(&resume.stdout);
    assert!(stdout.contains("checkpoint_count: 3"), "{stdout}");
    assert!(stdout.contains("next_sequence: 4"), "{stdout}");
    assert!(stdout.contains("last_kind: partial_output"), "{stdout}");
    assert!(stdout.contains("last_label: draft"), "{stdout}");
}

#[test]
fn jobs_wait_approval_pauses_and_lists_approval_wait_jobs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let enqueue = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "send_email",
            "--payload",
            "{\"draft\":\"d1\"}",
            "--effect-summary",
            "email:write approve:send",
            "--replay-key",
            "replay:email:d1",
        ])
        .output()
        .expect("run jobs enqueue");
    assert!(
        enqueue.status.success(),
        "enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&enqueue.stdout),
        String::from_utf8_lossy(&enqueue.stderr)
    );

    let wait = Command::new(corvid_bin())
        .args([
            "jobs",
            "wait-approval",
            "--state",
            state.to_str().unwrap(),
            "--worker-id",
            "worker-a",
            "--approval-id",
            "approval:send:d1",
            "--approval-expires-ms",
            "4102444800000",
            "--approval-reason",
            "send external email draft d1",
        ])
        .output()
        .expect("run approval wait");
    assert!(
        wait.status.success(),
        "approval wait failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&wait.stdout),
        String::from_utf8_lossy(&wait.stderr)
    );
    let stdout = String::from_utf8_lossy(&wait.stdout);
    assert!(stdout.contains("corvid jobs wait-approval"), "{stdout}");
    assert!(stdout.contains("status: approval_wait"), "{stdout}");
    assert!(stdout.contains("approval_id: approval:send:d1"), "{stdout}");
    assert!(
        stdout.contains("approval_expires_ms: 4102444800000"),
        "{stdout}"
    );
    assert!(
        stdout.contains("approval_reason: send external email draft d1"),
        "{stdout}"
    );
    assert!(stdout.contains("lease_owner: "), "{stdout}");

    let run = Command::new(corvid_bin())
        .args(["jobs", "run-one", "--state", state.to_str().unwrap()])
        .output()
        .expect("run jobs run-one");
    assert!(
        run.status.success(),
        "run-one failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("job: none"), "{stdout}");

    let approvals = Command::new(corvid_bin())
        .args(["jobs", "approvals", "--state", state.to_str().unwrap()])
        .output()
        .expect("list approval waits");
    assert!(
        approvals.status.success(),
        "approvals failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&approvals.stdout),
        String::from_utf8_lossy(&approvals.stderr)
    );
    let stdout = String::from_utf8_lossy(&approvals.stdout);
    assert!(stdout.contains("approval_wait_count: 1"), "{stdout}");
    assert!(stdout.contains("task: send_email"), "{stdout}");

    let approve = Command::new(corvid_bin())
        .args([
            "jobs",
            "approval",
            "decide",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
            "--approval-id",
            "approval:send:d1",
            "--decision",
            "approve",
            "--actor",
            "reviewer:u1",
            "--reason",
            "approved redacted email",
        ])
        .output()
        .expect("approve job");
    assert!(
        approve.status.success(),
        "approve failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&approve.stdout),
        String::from_utf8_lossy(&approve.stderr)
    );
    let stdout = String::from_utf8_lossy(&approve.stdout);
    assert!(stdout.contains("corvid jobs approval decide"), "{stdout}");
    assert!(stdout.contains("decision: approve"), "{stdout}");
    assert!(stdout.contains("status: pending"), "{stdout}");

    let audit = Command::new(corvid_bin())
        .args([
            "jobs",
            "approval",
            "audit",
            "--state",
            state.to_str().unwrap(),
            "--job",
            "job_1",
        ])
        .output()
        .expect("audit approval decision");
    assert!(
        audit.status.success(),
        "audit failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&audit.stdout),
        String::from_utf8_lossy(&audit.stderr)
    );
    let stdout = String::from_utf8_lossy(&audit.stdout);
    assert!(stdout.contains("audit_event_count: 1"), "{stdout}");
    assert!(stdout.contains("event_kind: approval_approve"), "{stdout}");
    assert!(stdout.contains("actor: reviewer:u1"), "{stdout}");
    assert!(stdout.contains("status_before: approval_wait"), "{stdout}");
    assert!(stdout.contains("status_after: pending"), "{stdout}");
    assert!(
        stdout.contains("reason: approved redacted email"),
        "{stdout}"
    );

    let resumed = Command::new(corvid_bin())
        .args([
            "jobs",
            "run-one",
            "--state",
            state.to_str().unwrap(),
            "--output-kind",
            "EmailSendResult",
            "--output-fingerprint",
            "sha256:redacted-email-send",
        ])
        .output()
        .expect("run approved job");
    assert!(
        resumed.status.success(),
        "run approved failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&resumed.stdout),
        String::from_utf8_lossy(&resumed.stderr)
    );
    let stdout = String::from_utf8_lossy(&resumed.stdout);
    assert!(stdout.contains("status: succeeded"), "{stdout}");

    let conn = Connection::open(&state).expect("open jobs db");
    let status: String = conn
        .query_row(
            "select status from queue_jobs where id = 'job_1'",
            [],
            |row| row.get(0),
        )
        .expect("read status");
    assert_eq!(status, "succeeded");
    let audit_count: i64 = conn
        .query_row("select count(*) from queue_job_audit_events", [], |row| {
            row.get(0)
        })
        .expect("count audit events");
    assert_eq!(audit_count, 1);
}

#[test]
fn jobs_dlq_inspects_dead_lettered_jobs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");

    let enqueue = Command::new(corvid_bin())
        .args([
            "jobs",
            "enqueue",
            "--state",
            state.to_str().unwrap(),
            "--task",
            "send_email",
            "--payload",
            "{\"draft\":\"d1\"}",
            "--max-retries",
            "0",
            "--replay-key",
            "replay:email:d1",
        ])
        .output()
        .expect("run jobs enqueue");
    assert!(
        enqueue.status.success(),
        "enqueue failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&enqueue.stdout),
        String::from_utf8_lossy(&enqueue.stderr)
    );

    let failed = Command::new(corvid_bin())
        .args([
            "jobs",
            "run-one",
            "--state",
            state.to_str().unwrap(),
            "--fail-kind",
            "provider_timeout",
            "--fail-fingerprint",
            "sha256:failure",
            "--retry-base-ms",
            "0",
        ])
        .output()
        .expect("run jobs failed attempt");
    assert!(
        failed.status.success(),
        "failed run failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&failed.stdout),
        String::from_utf8_lossy(&failed.stderr)
    );
    let stdout = String::from_utf8_lossy(&failed.stdout);
    assert!(stdout.contains("status: dead_lettered"), "{stdout}");
    assert!(
        stdout.contains("failure_fingerprint: sha256:failure"),
        "{stdout}"
    );

    let dlq = Command::new(corvid_bin())
        .args(["jobs", "dlq", "--state", state.to_str().unwrap()])
        .output()
        .expect("run jobs dlq");
    assert!(
        dlq.status.success(),
        "dlq failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&dlq.stdout),
        String::from_utf8_lossy(&dlq.stderr)
    );
    let stdout = String::from_utf8_lossy(&dlq.stdout);
    assert!(stdout.contains("corvid jobs dlq"), "{stdout}");
    assert!(stdout.contains("dead_lettered_count: 1"), "{stdout}");
    assert!(stdout.contains("task:send_email"), "{stdout}");
    assert!(stdout.contains("failure_kind:provider_timeout"), "{stdout}");
    assert!(
        stdout.contains("failure_fingerprint:sha256:failure"),
        "{stdout}"
    );
    assert!(stdout.contains("replay_key:replay:email:d1"), "{stdout}");
}

/// Slice 38K + 35V2-P38-C-1 integration: `corvid jobs run --source <path>.cor
/// --workers=N --max-runtime-ms=...` compiles the supplied source, wires
/// the resulting agents into the WorkerPool executor, drains every queued
/// job through the real Runtime, and reports the per-outcome counters.
/// Exercises the binary end-to-end through the new --source wiring (no
/// more no-op default — that path was a silent integrity hazard).
#[test]
fn jobs_run_multi_worker_drains_pending_jobs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs-38k.sqlite");
    let source_path = dir.path().join("jobs.cor");
    std::fs::write(
        &source_path,
        r#"
agent noop() -> String:
    return "ok"
"#,
    )
    .expect("write jobs.cor");

    // Enqueue 8 jobs so 4 workers each have ~2 to claim. Payload is the
    // empty JSON array — the `noop` agent takes no arguments.
    for i in 0..8 {
        let enqueue = Command::new(corvid_bin())
            .args([
                "jobs",
                "enqueue",
                "--state",
                state.to_str().unwrap(),
                "--task",
                "noop",
                "--payload",
                "[]",
                "--max-retries",
                "1",
                "--budget-usd",
                "0.0",
                "--effect-summary",
                "test",
                "--replay-key",
                &format!("rk:run:{i}"),
            ])
            .output()
            .expect("run jobs enqueue");
        assert!(
            enqueue.status.success(),
            "enqueue {i} failed: stderr={}",
            String::from_utf8_lossy(&enqueue.stderr),
        );
    }

    let run = Command::new(corvid_bin())
        .args([
            "jobs",
            "run",
            "--state",
            state.to_str().unwrap(),
            "--source",
            source_path.to_str().unwrap(),
            "--workers",
            "4",
            "--lease-ttl-ms",
            "5000",
            "--idle-poll-ms",
            "20",
            "--max-runtime-ms",
            "2000",
        ])
        .output()
        .expect("run jobs run");
    assert!(
        run.status.success(),
        "jobs run failed: stderr={}",
        String::from_utf8_lossy(&run.stderr),
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("workers: 4"), "{stdout}");
    assert!(stdout.contains("lease_ttl_ms: 5000"), "{stdout}");
    assert!(
        stdout.contains(&format!("source: {}", source_path.display())),
        "{stdout}"
    );
    // All 8 jobs run the real `noop` agent through the interpreter and
    // succeed.
    assert!(
        stdout.contains("succeeded=8"),
        "expected all 8 to succeed: {stdout}",
    );
    assert!(stdout.contains("failed=0"), "{stdout}");
}

/// Slice 35V2-P38-C-1 error-path: `corvid jobs run` without `--source`
/// must error with a helpful message that points at the smoke-test
/// affordance (`corvid jobs run-one`). Catches the no-source silent
/// integrity hazard the previous default behavior allowed.
#[test]
fn jobs_run_without_source_errors_with_helpful_message() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs-noargs.sqlite");
    let run = Command::new(corvid_bin())
        .args([
            "jobs",
            "run",
            "--state",
            state.to_str().unwrap(),
            "--workers",
            "1",
            "--max-runtime-ms",
            "100",
        ])
        .output()
        .expect("run jobs run");
    assert!(
        !run.status.success(),
        "jobs run without --source must fail; stdout={} stderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        combined.contains("--source"),
        "error message must mention --source: {combined}"
    );
    assert!(
        combined.contains("corvid jobs run-one"),
        "error message must point at the smoke-test affordance: {combined}"
    );
}

#[test]
fn resumed_checkpoint_preserves_step_and_tool_allowances() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("jobs.sqlite");
    let run = |args: &[&str], success: bool| {
        let output = Command::new(corvid_bin())
            .arg("jobs")
            .args(args)
            .arg("--state")
            .arg(&state)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), success, "{args:?}: {output:?}");
        String::from_utf8(if success {
            output.stdout
        } else {
            output.stderr
        })
        .unwrap()
    };
    run(&["enqueue", "--task", "sum", "--payload", "{}"], true);
    run(
        &[
            "loop",
            "limits",
            "--job",
            "job_1",
            "--max-steps",
            "2",
            "--max-tool-calls",
            "1",
        ],
        true,
    );
    let resume = || run(&["checkpoint", "resume", "--job", "job_1"], true);
    let record_command = |kind: &str, sequence: &str| {
        let mut cmd = Command::new(corvid_bin());
        cmd.args(["jobs", "checkpoint", "add", "--job", "job_1", "--label", "sum",
            "--kind", kind, "--payload", r#"{"total":2}"#, "--step-sequence", sequence,
            "--state"]).arg(&state);
        cmd
    };
    let record = |kind, sequence, success| {
        let out = record_command(kind, sequence).output().unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        String::from_utf8(if success {out.stdout} else {out.stderr}).unwrap()
    };
    assert!(resume().contains("remaining_steps: 2"));
    let start = || {
        record_command("tool-result", "1").stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped()).spawn().unwrap()
    };
    let results = [start(), start()].map(|child| child.wait_with_output().unwrap());
    assert_eq!(results.iter().filter(|out| out.status.success()).count(), 1, "{results:?}");
    let rejected = results.iter().find(|out| !out.status.success()).unwrap();
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("next sequence is 2"), "{rejected:?}");
    assert!(record("tool-result", "1", false).contains("next sequence is 2"));
    assert!(record("tool-result", "2", false).contains("max_tool_calls"));
    let restored = resume();
    for expected in [
        "next_sequence: 2",
        "remaining_steps: 1",
        "remaining_tool_calls: 0",
        "last_kind: tool_result",
    ] {
        assert!(restored.contains(expected), "{restored}");
    }
    let snapshot = run(&["checkpoint", "resume", "--job", "job_1", "--json"], true);
    let snapshot: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    assert_eq!(
        snapshot["checkpoints"][0]["payload"],
        serde_json::json!({"total":2})
    );
    assert_eq!(snapshot["remaining_steps"], 1);
    assert_eq!(snapshot["remaining_tool_calls"], 0);
    record("agent-step", "2", true);
    assert!(record("agent-step", "3", false).contains("max_steps"));
    let restored = resume();
    assert!(
        restored.contains("remaining_steps: 0") && restored.contains("next_sequence: 3"),
        "{restored}"
    );
}

/// A job's retries come from `--max-retries`, else from its agent's
/// declared `@retry(max_attempts: N)` (N - 1), else none: a job never
/// repeats work no one chose to repeat.
#[test]
fn a_jobs_retries_come_from_the_flag_else_the_agents_retry_else_none() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = dir.path().join("main.cor");
    std::fs::write(
        &source,
        "@retry(max_attempts: 4, backoff: linear 100)\nagent nightly() -> Int:\n    return 1\n\nagent once() -> Int:\n    return 2\n",
    )
    .unwrap();
    let enqueue = |task: &str, extra: &[&str]| {
        let state = dir.path().join(format!("{task}-{}.sqlite", extra.len()));
        let mut args = vec!["jobs", "enqueue", "--state", state.to_str().unwrap(), "--task", task, "--payload", "[]"];
        args.extend_from_slice(extra);
        let out = Command::new(corvid_bin()).args(&args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        stdout.lines().find(|line| line.starts_with("max_retries:")).unwrap_or_default().to_string()
    };
    let src = source.to_str().unwrap();
    assert_eq!(enqueue("nightly", &["--source", src]), "max_retries: 3", "@retry(max_attempts: 4)");
    assert_eq!(enqueue("once", &["--source", src]), "max_retries: 0", "no @retry, no retries");
    assert_eq!(enqueue("nightly", &["--source", src, "--max-retries", "1"]), "max_retries: 1", "the flag wins");
    assert_eq!(enqueue("nightly", &[]), "max_retries: 0", "without the program, none");
}

/// A dollar amount given to `corvid jobs` that is negative, NaN or
/// infinite used to be stored as zero, or for a loop's spend limit dropped
/// so the loop ran with no limit. Each flag refuses it by name, exits with
/// a failure, and stores nothing.
#[test]
fn jobs_refuse_a_dollar_amount_that_is_not_zero_or_more() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");
    let state_arg = state.to_str().unwrap();
    let run = |args: &[&str]| Command::new(corvid_bin()).args(args).output().expect("run corvid jobs");

    let refused = run(&["jobs", "enqueue", "--state", state_arg, "--task", "brief", "--budget-usd=NaN"]);
    assert!(!refused.status.success(), "a NaN budget was accepted");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("std.queue job budget_usd must be a number of dollars, zero or more, such as 0.25; NaN is not"),
        "{stderr}"
    );

    let refused = run(&[
        "jobs", "schedule", "add", "--state", state_arg, "--id", "nightly", "--cron", "0 2 * * *", "--zone",
        "UTC", "--task", "nightly", "--budget-usd=inf",
    ]);
    assert!(!refused.status.success(), "an infinite schedule budget was accepted");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("std.queue schedule budget_usd must be a number of dollars"), "{stderr}");

    let enqueued = run(&["jobs", "enqueue", "--state", state_arg, "--task", "brief"]);
    assert!(enqueued.status.success(), "{}", String::from_utf8_lossy(&enqueued.stderr));
    let refused = run(&["jobs", "loop", "limits", "--state", state_arg, "--job", "job_1", "--max-spend-usd=-1"]);
    assert!(!refused.status.success(), "a negative spend limit was accepted");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("std.queue loop limit max_spend_usd must be a number of dollars, zero or more, such as 0.25; -1 is not"),
        "{stderr}"
    );
    let refused = run(&[
        "jobs", "loop", "record", "--state", state_arg, "--job", "job_1", "--spend-usd=NaN", "--actor", "worker-a",
    ]);
    assert!(!refused.status.success(), "a NaN step spend was accepted");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("std.queue loop usage spend_usd must be a number of dollars"), "{stderr}");

    let conn = Connection::open(&state).expect("open jobs db");
    let jobs: i64 = conn.query_row("select count(*) from queue_jobs", [], |row| row.get(0)).unwrap();
    let schedules: i64 = conn.query_row("select count(*) from queue_schedules", [], |row| row.get(0)).unwrap();
    let limits: i64 = conn.query_row("select count(*) from queue_job_loop_limits", [], |row| row.get(0)).unwrap();
    assert_eq!((jobs, schedules, limits), (1, 0, 0));
}

/// A job stored for an agent the program no longer declares (here added by
/// hand, as a job stored before a rename would be) is reported by
/// `corvid jobs run` as failed, with the reason, while the worker runs, and
/// is not run again: its record is dead-lettered with the reason, and a
/// second run leaves it alone. It was once counted as `skipped` and nothing
/// more, and taken again every time its lease ran out.
#[test]
fn jobs_run_reports_a_job_whose_agent_is_gone_and_does_not_run_it_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");
    let source_path = dir.path().join("jobs.cor");
    std::fs::write(&source_path, "agent noop() -> String:\n    return \"ok\"\n").expect("write jobs.cor");

    let enqueue = Command::new(corvid_bin())
        .args(["jobs", "enqueue", "--state", state.to_str().unwrap(), "--task", "nightly", "--payload", "[]", "--max-retries", "3"])
        .output()
        .expect("run jobs enqueue");
    assert!(enqueue.status.success(), "{}", String::from_utf8_lossy(&enqueue.stderr));
    let job_id: String = Connection::open(&state)
        .unwrap()
        .query_row("select id from queue_jobs", [], |row| row.get(0))
        .unwrap();

    let run = || {
        let output = Command::new(corvid_bin())
            .args([
                "jobs", "run", "--state", state.to_str().unwrap(), "--source", source_path.to_str().unwrap(),
                "--lease-ttl-ms", "50", "--idle-poll-ms", "20", "--max-runtime-ms", "1000",
            ])
            .output()
            .expect("run jobs run");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let first = run();
    assert!(
        first.contains(&format!(
            "job {job_id} failed and will not run again (AgentNotDeclared): the program declares no agent or action named `nightly`"
        )),
        "the worker says which job failed and why: {first}"
    );
    assert!(first.contains(&format!("corvid jobs retry --job {job_id}")), "{first}");
    assert!(first.contains("result: succeeded=0 failed=1 waiting=0 skipped=0 total=1"), "{first}");

    let inspect = Command::new(corvid_bin())
        .args(["jobs", "inspect", "--state", state.to_str().unwrap(), "--job", &job_id])
        .output()
        .expect("run jobs inspect");
    let record = String::from_utf8_lossy(&inspect.stdout);
    assert!(record.contains("dead_lettered"), "{record}");
    assert!(record.contains("AgentNotDeclared"), "{record}");
    assert!(record.contains("no agent or action named `nightly`"), "{record}");

    let second = run();
    assert!(second.contains("result: succeeded=0 failed=0 waiting=0 skipped=0 total=0"), "the job is not run again: {second}");
}

/// What a failed job's agent said can quote a value it was given, and the
/// worker prints a dead-lettered job's reason as it happens. Every secret
/// the worker's environment names is replaced before the reason is stored
/// or printed. A record an earlier release wrote holds the reason as it
/// was, so every command that shows one replaces them again. No assertion message here shows the output, so a
/// failure cannot print the value either.
#[test]
fn a_dead_lettered_jobs_reason_never_shows_a_secret() {
    const FAKE: &str = "fake-secret-for-test";
    let dir = tempfile::tempdir().expect("tempdir");
    let state = dir.path().join("jobs.sqlite");
    let source_path = dir.path().join("jobs.cor");
    std::fs::write(
        &source_path,
        "type Code:\n    text: String where len_between(1, 4)\n\nagent remember(given: String) -> String:\n    code = Code(given)\n    return code.text\n",
    )
    .expect("write jobs.cor");
    let corvid = |args: &[&str]| {
        let output = Command::new(corvid_bin())
            .args(args)
            .env("CORVID_JOBS_TEST_FAKE_SECRET", FAKE)
            .output()
            .expect("run corvid");
        assert!(output.status.success(), "corvid {} did not succeed", args[1]);
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let state_arg = state.to_str().unwrap();
    corvid(&["jobs", "enqueue", "--state", state_arg, "--task", "remember", "--payload", &format!("[\"{FAKE}\"]"), "--max-retries", "0"]);
    let job_id: String = Connection::open(&state).unwrap().query_row("select id from queue_jobs", [], |row| row.get(0)).unwrap();

    let run = corvid(&[
        "jobs", "run", "--state", state_arg, "--source", source_path.to_str().unwrap(),
        "--lease-ttl-ms", "5000", "--idle-poll-ms", "20", "--max-runtime-ms", "1500",
    ]);
    let line = run
        .lines()
        .find(|line| line.starts_with(&format!("job {job_id} failed and will not run again (AgentInterpreter)")))
        .expect("the worker prints the dead-lettered job")
        .to_string();
    assert!(!line.contains(FAKE), "the printed reason holds the secret");
    assert!(line.contains("<redacted>"), "the printed reason shows where the secret was");
    assert!(!run.contains(FAKE), "the worker's output holds the secret");

    let stored: String = Connection::open(&state)
        .unwrap()
        .query_row("select failure_fingerprint from queue_jobs", [], |row| row.get(0))
        .unwrap();
    assert!(!stored.contains(FAKE) && stored.contains("<redacted>"), "the stored reason holds the secret");

    // The record as an earlier release wrote it.
    Connection::open(&state)
        .unwrap()
        .execute("update queue_jobs set failure_fingerprint = ?1", [format!("the value \"{FAKE}\" breaks the rule")])
        .unwrap();
    let dlq = corvid(&["jobs", "dlq", "--state", state_arg]);
    assert!(dlq.contains(&job_id) && dlq.contains("<redacted>"), "dlq lists the job with the reason replaced");
    assert!(!dlq.contains(FAKE), "dlq shows the secret");
    let inspect = corvid(&["jobs", "inspect", "--state", state_arg, "--job", &job_id]);
    assert!(inspect.contains("<redacted>"), "inspect shows the reason replaced");
    assert!(!inspect.contains(FAKE), "inspect shows the secret");
    for command in ["explain", "export-trace"] {
        let said = corvid(&["jobs", command, "--state", state_arg, "--job", &job_id]);
        assert!(said.contains("<redacted>"), "{command} shows the reason replaced");
        assert!(!said.contains(FAKE), "{command} shows the secret");
    }
}
