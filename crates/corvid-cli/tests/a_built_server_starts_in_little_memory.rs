//! A built server checks at its start that its handlers are the ones it was
//! built with. It reads that file, which is large, a piece at a time. Read
//! whole, it took as much new memory as the file is long at every start:
//! more than a small container has, and over a minute to be given on a
//! machine short of free pages, as one is just after a build.
//!
//! The most memory the server ever held is read from Linux, which keeps it
//! for each process.
#![cfg(target_os = "linux")]

mod serve_support;

const PROGRAM: &str = r#"traces: none

server greeter:
    timeout: 30s

    route GET "/hello" -> json String:
        return "hello"
"#;

#[test]
fn a_built_server_starts_without_holding_its_handlers_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (mut server, port) = serve_support::serve_on_its_own_port(&mut serve_support::built_server(dir.path()));
    let answer = serve_support::request(port, "GET", "/hello", "", &[]);
    let status = std::fs::read_to_string(format!("/proc/{}/status", server.id())).unwrap();
    let _ = server.kill();
    let _ = server.wait();
    assert_eq!(answer.map(|(status, _, body)| (status, body)), Some((200, serde_json::json!("hello"))));

    let handlers = std::fs::metadata(dir.path().join("target/bin/main-routes")).expect("the server's handlers").len() / 1024;
    let most: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|held| held.trim().strip_suffix(" kB")?.trim().parse().ok())
        .expect("the most memory the server held");
    assert!(most < handlers / 2, "the server held {most} kB at most, and its handlers are {handlers} kB: they were read whole");
}
