//! Both worker commands check the program's tables before registering a
//! schedule, building a runner or taking a job from the queue.
use std::process::Command;

const SOURCE: &str = r#"database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket:
    key id: Int
    subject: String

agent count(label: String) -> String:
    return match Ticket.get(1):
        Some(ticket) -> ticket.subject
        None -> label

schedule "* * * * * *" zone "UTC" -> count("tickets"):
    missed: run once
    retries: 3
"#;

fn check_worker(command: &str, native: bool) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, SOURCE).unwrap();
    if native {
        std::fs::write(dir.path().join("corvid.toml"), "[jobs]\nrun = \"native\"\n").unwrap();
    }
    let run = |args: &[&str], success: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };
    let args = [
        command,
        "run",
        "--source",
        "main.cor",
        "--state",
        "queue.sqlite",
        "--max-runtime-ms",
        "120",
    ];
    let refused = || {
        let text = run(&args, false);
        assert!(
            text.contains(&format!("`corvid {command} run` did not start")),
            "{text}"
        );
        assert!(text.contains("Ticket") && text.contains("desk"), "{text}");
        assert!(
            text.contains("corvid migrate plan") && text.contains("corvid migrate up"),
            "{text}"
        );
        assert!(
            !text.contains("schedule registered") && !text.contains("jobs run:"),
            "{text}"
        );
        text
    };
    refused();
    run(&["migrate", "plan", "main.cor"], true);
    run(&["migrate", "up", "--database", "desk.sqlite"], true);
    let started = run(&args, true);
    assert!(
        started.contains(if native {
            "jobs run: native"
        } else {
            "jobs run: interpreter"
        }),
        "{started}"
    );
    std::fs::write(
        &source,
        SOURCE.replace("subject: String", "subject: String\n    owner: String"),
    )
    .unwrap();
    assert!(refused().contains("owner"));
}

#[test]
fn jobs_wait_for_migrations() {
    check_worker("jobs", false);
    check_worker("jobs", true);
}

#[test]
fn schedules_wait_for_migrations() {
    check_worker("schedule", false);
    check_worker("schedule", true);
}
