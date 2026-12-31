//! A built server whose start is slow says which step it is on, so a slow
//! start is never taken for a hung one. The program's database accepts the
//! connection and then says nothing for five seconds, so the server's check
//! of its tables waits: the log says, while it waits, that the server is
//! still starting and what it is doing.

mod serve_support;

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PROGRAM: &str = r#"database desk:
    engine: postgres
    location: env("CORVID_TEST_SILENT_DATABASE_URL")
    tls: disabled
    connections: 2

table Note in desk:
    key id: Int numbered
    text: String

traces: none

server desk_api:
    timeout: 30s

    route GET "/notes" -> json Int:
        return Note.all().count()
"#;

#[test]
fn a_slow_start_says_what_it_is_doing() {
    // A database that takes the connection and answers nothing for five
    // seconds, then goes.
    let database = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = database.local_addr().unwrap();
    std::thread::spawn(move || {
        for connection in database.incoming().flatten() {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                drop(connection);
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let mut command = serve_support::built_server(dir.path());
    command.env("CORVID_TEST_SILENT_DATABASE_URL", format!("postgres://corvid:corvid@{address}/corvid"));
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (said, heard) = mpsc::channel();
    for pipe in [Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>, Box::new(child.stderr.take().unwrap())] {
        let said = said.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = said.send((Instant::now(), line));
            }
        });
    }
    drop(said);
    // Every line, until the server listens or stops.
    let started = Instant::now();
    let mut log = Vec::new();
    while let Ok((at, line)) = heard.recv_timeout(Duration::from_secs(60)) {
        eprintln!("{:>5.1} s {line}", (at - started).as_secs_f32());
        let listening = line.starts_with("listening: ");
        log.push((at - started, line));
        if listening {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let still: Vec<&(Duration, String)> = log.iter().filter(|(_, line)| line.starts_with("corvid: still starting, ")).collect();
    assert!(!still.is_empty(), "a start that waited five seconds said nothing of it: {log:#?}");
    let (at, line) = still[0];
    assert!(*at < Duration::from_secs(5), "it was said while the start waited, not after: {log:#?}");
    assert!(line.ends_with(" s in: checking its settings and tables"), "it named the step it waited in: {line}");
}
