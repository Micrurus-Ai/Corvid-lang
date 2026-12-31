
/// The one runner a server whose program imports Python keeps to hold
/// Python for every request (`docs/proposals/a-built-server-keeps-python-warm.md`).
///
/// It starts before any thread does, so every route runner inherits where
/// it listens. It runs one call at a time, as `corvid serve` does, and a
/// module keeps what it holds between requests while it lives. When it
/// stops, the server says so and starts another, where the first one
/// listened; that one starts with fresh module state. It does so for as
/// long as the server runs, waiting longer before each new start while they
/// stop soon after it, up to a minute. A call that was in
/// the stopped host is never sent again: it answers that Python is not
/// there, since it may already have done what it does.
mod python_host {
    use std::io::BufRead;
    use std::process::{Child, ChildStdin, Stdio};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const HOST_ENV: &str = __HOST_ENV__;
    const ADDRESS_ENV: &str = __ADDRESS_ENV__;
    const TOKEN_ENV: &str = __TOKEN_ENV__;
    const PORT_ENV: &str = __PORT_ENV__;

    /// The host's input, held open while the server runs: when this
    /// process ends, the host's input closes and it ends too.
    static INPUT: Mutex<Option<ChildStdin>> = Mutex::new(None);

    /// Start the host for a program that imports Python, and hand every
    /// runner started after this where it is. A program that imports none
    /// keeps no host and needs no Python.
    pub fn start() -> Result<(), String> {
        if !super::CHECKS_PYTHON {
            return Ok(());
        }
        let (child, address, token) = spawn(None)?;
        let port = address.rsplit_once(':').map(|(_, port)| port.to_string()).unwrap_or_default();
        std::env::set_var(ADDRESS_ENV, &address);
        std::env::set_var(TOKEN_ENV, &token);
        std::thread::spawn(move || watch(child, port, token));
        Ok(())
    }

    /// Start a host, the first (`None`) or again where the first listened,
    /// with its token, and read where it listens.
    fn spawn(again: Option<(&str, &str)>) -> Result<(Child, String, String), String> {
        let mut command = super::handler_command().map_err(|error| format!("this server cannot start: its Python host did not start: {error}"))?;
        command.env(HOST_ENV, "serve").env_remove(ADDRESS_ENV).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        match again {
            Some((port, token)) => command.env(PORT_ENV, port).env(TOKEN_ENV, token),
            None => command.env_remove(PORT_ENV).env_remove(TOKEN_ENV),
        };
        let mut child = command.spawn().map_err(|error| format!("this server cannot start: its Python host did not start: {error}"))?;
        // The host's first line holds the token. It is read here and kept
        // only in the environment runners inherit; it is never printed.
        let mut line = String::new();
        let mut output = child.stdout.take().map(std::io::BufReader::new);
        let read = output.as_mut().map(|out| out.read_line(&mut line));
        let Some((address, token)) = line.trim().split_once(' ').filter(|_| matches!(read, Some(Ok(n)) if n > 0)) else {
            let _ = child.kill();
            let out = child.wait_with_output().map(|out| String::from_utf8_lossy(&out.stderr).trim().to_string()).unwrap_or_default();
            return Err(if out.is_empty() { "this server cannot start: its Python host stopped before it listened".to_string() } else { out });
        };
        let (address, token) = (address.to_string(), token.to_string());
        // What Python prints after that line reaches the server's own
        // output, and what it writes to its error stream the server's error
        // stream, as under `corvid serve`, where Python runs inside the
        // server. Both are passed on as they come, so a full pipe never
        // stops the host, and the host's output stays open: closed, a
        // `print()` in Python would fail the call it was in.
        if let Some(mut out) = output {
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut out, &mut std::io::stdout());
            });
        }
        // What the host writes to its error stream, such as a Python
        // traceback, reaches this server's log line by line, as every line
        // of it does (`say!`).
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                    say!("{line}");
                }
            });
        }
        *INPUT.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = child.stdin.take();
        Ok((child, address, token))
    }

    /// Each time the host stops, say so and start another, for as long as
    /// the server runs. The first start again is at once; while hosts keep
    /// stopping within a minute of their start, each next one waits longer.
    fn watch(child: Child, port: String, token: String) {
        const LONGEST_WAIT: Duration = Duration::from_secs(60);
        let mut running = Some(child);
        let mut wait = Duration::ZERO;
        loop {
            let started = Instant::now();
            let stopped = match running.take() {
                Some(mut child) => {
                    let ended = child.wait().map(|status| status.to_string()).unwrap_or_else(|error| error.to_string());
                    if started.elapsed() >= LONGEST_WAIT {
                        wait = Duration::ZERO;
                    }
                    format!("the Python host stopped ({ended})")
                }
                None => "the Python host is not running".to_string(),
            };
            if wait.is_zero() {
                say!("corvid: {stopped}; starting it again, with fresh module state");
            } else {
                say!("corvid: {stopped}; starting it again in {} seconds, with fresh module state. Until then a call to Python answers that Python is not available", wait.as_secs());
            }
            std::thread::sleep(wait);
            wait = (wait * 2).clamp(Duration::from_secs(1), LONGEST_WAIT);
            match spawn(Some((&port, &token))) {
                Ok((child, _, _)) => running = Some(child),
                Err(error) => say!("corvid: the Python host could not start again ({error})"),
            }
        }
    }
}
