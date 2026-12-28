/// This server's start
/// (`docs/proposals/a-built-server-holds-its-own-start.md`).
///
/// A call a person made is recorded `pending` until it ends. When a server
/// stops before a call answers, or is killed, the record would say
/// `pending` for ever. So each start of a server holds a lock the
/// operating system lets go of when the process ends, and each record says
/// which start ran its call. This server holds its start's lock itself, by
/// the runtime's own lock code (`live_process`), so the lock ends the
/// instant this server does, however it ends. Ending calls needs the
/// activity store, which this server does not carry, so a runner does that:
/// once at start for the servers that have ended, and once at a stop on
/// purpose for this one. A server that keeps nothing between starts keeps
/// no start either.
mod server_start {
    use crate::live_process::LiveProcess;
    use std::path::Path;
    use std::process::Stdio;
    use std::sync::Mutex;

    const SERVER_START_ENV: &str = __SERVER_START_ENV__;
    const END_ENDED_ENV: &str = __END_ENDED_ENV__;
    const END_OWN_ENV: &str = __END_OWN_ENV__;
    const STARTS_DIR: &str = __STARTS_DIR__;

    /// This server's start, while it runs.
    static HELD: Mutex<Option<LiveProcess>> = Mutex::new(None);

    /// Begin this server's start, before any thread starts, so every runner
    /// inherits its ID, and have a runner end the calls of the servers that
    /// have ended. This server's own lock is held first, so its start is
    /// never one of them.
    pub fn begin() -> Result<(), String> {
        let Some(dir) = std::env::var_os(super::DATA_DIR_ENV).filter(|dir| !dir.is_empty()) else {
            return Ok(());
        };
        let start = LiveProcess::open_with(&Path::new(&dir).join(STARTS_DIR), draw).map_err(|error| format!("this server cannot record its start: {error}"))?;
        std::env::set_var(SERVER_START_ENV, start.name());
        *HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(start);
        let ended = super::handler_command().and_then(|mut command| command
            .env(END_ENDED_ENV, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output())
            .map_err(|error| format!("this server cannot start: the runner that ends the calls of servers that have ended did not start: {error}"))?;
        let said = String::from_utf8_lossy(&ended.stderr);
        if !ended.status.success() {
            HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
            let said = said.trim();
            let said = said.strip_prefix("corvid: ").unwrap_or(said);
            return Err(if said.is_empty() { "this server cannot start: the runner that ends the calls of servers that have ended stopped".to_string() } else { said.to_string() });
        }
        // What it said, such as the calls it recorded as stopped.
        eprint!("{said}");
        Ok(())
    }

    /// This server stops on purpose: a runner records the calls its start
    /// is cutting off as stopped, and then the start is let go, before it
    /// exits.
    pub fn end() {
        let Some(start) = HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() else {
            return;
        };
        let _ = super::handler_command().and_then(|mut command| command.env(END_OWN_ENV, "1").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit()).status());
        drop(start);
    }

    /// Sixteen bytes from the operating system's random source, for the
    /// start's name.
    fn draw(bytes: &mut [u8; 16]) -> Result<(), String> {
        getrandom::fill(bytes).map_err(|error| error.to_string())
    }
}

/// The runtime's lock rule, written here from
/// `corvid_runtime::process_lock` when the server is built.
#[allow(dead_code)]
mod process_lock {
__PROCESS_LOCK_SOURCE__
}

/// A process others can ask about, written here from
/// `corvid_runtime::live_process` when the server is built, so this server
/// holds its start by the code `corvid serve` holds its own by.
#[allow(dead_code)]
mod live_process {
__LIVE_PROCESS_SOURCE__
}
