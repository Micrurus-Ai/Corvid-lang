/// The runner a server keeps to hold its start
/// (`docs/proposals/a-request-that-never-answered-is-recorded.md`).
///
/// A call a person made is recorded `pending` until it ends. When a server
/// stops before a call answers, or is killed, the record would say
/// `pending` for ever. So each start of a server holds a lock the
/// operating system lets go of when the process ends, and each record says
/// which start ran its call. This server carries no runtime, so one runner
/// holds the lock for it: it ends the calls of servers that have ended,
/// gives the start's ID, which every route runner inherits, and holds the
/// lock until this server lets it go. A server that keeps nothing between
/// starts keeps no start either.
mod server_start {
    use std::io::{BufRead, Write};
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;

    const HOLD_START_ENV: &str = __HOLD_START_ENV__;
    const SERVER_START_ENV: &str = __SERVER_START_ENV__;
    const STOP_LINE: &str = __STOP_LINE__;

    /// The runner holding this server's start, while it runs.
    static HOLDER: Mutex<Option<Child>> = Mutex::new(None);

    /// Begin this server's start, before any thread starts, so every runner
    /// inherits its ID.
    pub fn begin() -> Result<(), String> {
        if std::env::var_os(super::DATA_DIR_ENV).map_or(true, |dir| dir.is_empty()) {
            return Ok(());
        }
        let mut child = Command::new(super::HANDLER)
            .env(HOLD_START_ENV, "1")
            .env_remove(SERVER_START_ENV)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("this server cannot start: the runner that records its start did not start: {error}"))?;
        let mut line = String::new();
        let read = child.stdout.take().map(std::io::BufReader::new).map(|mut out| out.read_line(&mut line));
        let id = line.trim().to_string();
        if id.is_empty() || !matches!(read, Some(Ok(n)) if n > 0) {
            let _ = child.kill();
            let said = child.wait_with_output().map(|out| String::from_utf8_lossy(&out.stderr).trim().to_string()).unwrap_or_default();
            return Err(if said.is_empty() { "this server cannot start: the runner that records its start stopped before it said the start's ID".to_string() } else { said });
        }
        // What it says, such as the calls it recorded as stopped, reaches
        // this server's error stream as it comes.
        if let Some(mut err) = child.stderr.take() {
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut err, &mut std::io::stderr());
            });
        }
        std::env::set_var(SERVER_START_ENV, &id);
        *HOLDER.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(child);
        Ok(())
    }

    /// This server stops on purpose: the calls its start is cutting off are
    /// recorded as stopped, and the start is let go, before it exits.
    pub fn end() {
        let Some(mut child) = HOLDER.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() else {
            return;
        };
        if let Some(mut input) = child.stdin.take() {
            let _ = writeln!(input, "{STOP_LINE}");
        }
        let _ = child.wait();
    }
}
