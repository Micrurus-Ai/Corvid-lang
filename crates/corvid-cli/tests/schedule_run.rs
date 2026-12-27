//! End-to-end pins for the governed-cron scheduler runner.
//!
//! `corvid schedule run` registers every `schedule` declaration as a
//! durable-queue schedule manifest and fires due jobs through the
//! worker pool. The happy path uses an every-second cron so a short
//! bounded run observes real fires executing the target agent; the
//! refusal paths pin the literal-args contract and the empty-source
//! diagnostic.

use std::path::Path;
use std::process::Command;

fn run_corvid(args: &[&str], cwd: &Path) -> std::process::Output {
    let exe = env!("CARGO_BIN_EXE_corvid");
    Command::new(exe)
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("run corvid")
}

#[test]
fn schedule_run_fires_due_jobs_through_the_worker_pool() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("sched.cor"),
        "agent heartbeat(label: String) -> String:\n    return label + \"-fired\"\n\nschedule \"* * * * * *\" zone \"UTC\" -> heartbeat(\"tick\"):\n    missed: run once\n    retries: 3\n",
    )
    .expect("write source");

    let output = run_corvid(
        &[
            "schedule",
            "run",
            "--source",
            "sched.cor",
            "--state",
            "jobs.sqlite",
            "--max-runtime-ms",
            "3500",
            "--poll-ms",
            "250",
        ],
        dir.path(),
    );
    assert!(
        output.status.success(),
        "schedule run failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("schedule registered: sched_heartbeat_0"),
        "manifest registration must be reported; got: {stdout}"
    );
    // An every-second cron over a ~3.5s window must fire at least
    // once, and every fire must execute the agent successfully (the
    // executor unwraps the schedule-fire envelope into positional
    // args).
    let succeeded: u64 = stdout
        .lines()
        .find_map(|line| line.strip_prefix("result: succeeded="))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("missing result line in: {stdout}"));
    assert!(
        succeeded >= 1,
        "at least one scheduled fire must succeed; got: {stdout}"
    );
    assert!(
        stdout.contains("failed=0"),
        "no fire may fail; got: {stdout}"
    );
}

#[test]
fn schedule_run_refuses_non_literal_arguments() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("bad.cor"),
        "agent heartbeat(label: String) -> String:\n    return label\n\nagent make_label() -> String:\n    return \"x\"\n\nschedule \"* * * * * *\" zone \"UTC\" -> heartbeat(make_label()):\n    missed: run once\n    retries: 3\n",
    )
    .expect("write source");

    let output = run_corvid(
        &[
            "schedule",
            "run",
            "--source",
            "bad.cor",
            "--state",
            "jobs.sqlite",
            "--max-runtime-ms",
            "500",
        ],
        dir.path(),
    );
    assert!(
        !output.status.success(),
        "non-literal schedule args must refuse"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("argument 1 is not a literal"),
        "diagnostic must name the offending argument; got: {stderr}"
    );
    assert!(
        stderr.contains("move computation"),
        "diagnostic must state the fix; got: {stderr}"
    );
}

#[test]
fn schedule_run_refuses_source_without_schedules() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("none.cor"),
        "agent main() -> String:\n    return \"no schedules\"\n",
    )
    .expect("write source");

    let output = run_corvid(
        &[
            "schedule",
            "run",
            "--source",
            "none.cor",
            "--state",
            "jobs.sqlite",
        ],
        dir.path(),
    );
    assert!(!output.status.success(), "no schedules must refuse");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("declares no `schedule` blocks"),
        "diagnostic must state the reason; got: {stderr}"
    );
}

/// A scheduled job runs on the worker `corvid jobs run` uses, so it has
/// the project's model wiring: the starter's agent asks a prompt, and the
/// project answers it from its recorded answers with no key. The schedule
/// command once built its own bare runtime, with no model at all, no
/// `[io]` or `[http]` policy and no durable journal, so this fire failed.
#[test]
fn a_scheduled_job_has_the_projects_model_wiring() {
    let dir = tempfile::tempdir().expect("tempdir");
    let created = run_corvid(&["new", "notes"], dir.path());
    assert!(created.status.success(), "{}", String::from_utf8_lossy(&created.stderr));
    let project = dir.path().join("notes");
    let main = project.join("src/main.cor");
    let mut source = std::fs::read_to_string(&main).expect("starter source");
    assert!(source.contains("agent main("), "the starter's entry agent: {source}");
    source.push_str("\nschedule \"* * * * * *\" zone \"UTC\" -> main():\n    missed: run once\n    retries: 3\n");
    std::fs::write(&main, source).expect("write source");

    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["schedule", "run", "--source", "src/main.cor", "--state", "jobs.sqlite", "--max-runtime-ms", "3500", "--poll-ms", "250"])
        .current_dir(&project)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("GEMINI_API_KEY")
        .env_remove("CORVID_MODEL")
        .output()
        .expect("run corvid");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stdout={stdout} stderr={stderr}");
    let succeeded: u64 = stdout
        .lines()
        .find_map(|line| line.strip_prefix("result: succeeded="))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("missing result line in: {stdout}"));
    assert!(succeeded >= 1, "the scheduled prompt call must be answered: stdout={stdout} stderr={stderr}");
    assert!(stdout.contains("failed=0"), "no fire may fail: stdout={stdout} stderr={stderr}");
}

/// A schedule of an agent another file declares, imported under a name of
/// this file's own (`use nightly as overnight`), runs that agent at each
/// fire. The job names the agent the compiler bound the target to; it once
/// named `overnight`, which no agent has, and every fire was skipped.
#[test]
fn schedule_run_fires_an_agent_imported_under_another_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("counting.cor"),
        "public agent nightly(label: String) -> String:\n    return label + \"-fired\"\n",
    )
    .expect("write module");
    std::fs::write(
        dir.path().join("sched.cor"),
        "import \"./counting\" use nightly as overnight\n\nschedule \"* * * * * *\" zone \"UTC\" -> overnight(\"tick\"):\n    missed: run once\n    retries: 0\n",
    )
    .expect("write source");

    let output = run_corvid(
        &["schedule", "run", "--source", "sched.cor", "--state", "jobs.sqlite", "--max-runtime-ms", "3500", "--poll-ms", "250"],
        dir.path(),
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "stdout={stdout} stderr={}", String::from_utf8_lossy(&output.stderr));
    assert!(stdout.contains("-> counting.nightly(1 arg)"), "the job names the agent itself, by its module and its name: {stdout}");
    assert!(
        !stdout.contains("succeeded=0") && stdout.contains("failed=0") && stdout.contains("waiting=0") && stdout.contains("skipped=0"),
        "every fire ran the imported agent: {stdout}"
    );
}
