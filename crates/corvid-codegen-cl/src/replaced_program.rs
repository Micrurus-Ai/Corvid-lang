//! Making way for a program that is built again.
//!
//! On Windows a program's file cannot be replaced while it runs. A server
//! that was just stopped may leave a request's runner behind for a moment,
//! and a build started then ended in the linker's words: `LNK1104: cannot
//! open file 'target\bin\main-routes.exe'`. The build waits for the old
//! program to end, and says which one to stop when it does not.
//!
//! Elsewhere a running program keeps the file it was started from: its name
//! can be removed and given to another, though its file cannot be written
//! over, which ended a build beside a running server with "Text file busy".

use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a build waits for a program built before to end.
const WAIT: Duration = Duration::from_secs(10);

/// Remove the program at `path`, if there is one, so another can be
/// written there. The error is the whole sentence for the author.
pub fn make_way_for(path: &Path) -> Result<(), String> {
    remove_when_free(path, WAIT, &|path| std::fs::remove_file(path), &held_by_a_running_program)
}

/// What Windows answers for the file of a program that runs, and for one
/// another program reads (32, a sharing violation). Anywhere else a refusal
/// is about the folder, and waiting does not change it.
fn held_by_a_running_program(error: &std::io::Error) -> bool {
    cfg!(windows) && (error.kind() == ErrorKind::PermissionDenied || error.raw_os_error() == Some(32))
}

fn remove_when_free(
    path: &Path,
    wait: Duration,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    held: &dyn Fn(&std::io::Error) -> bool,
) -> Result<(), String> {
    let started = Instant::now();
    loop {
        match remove(path) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) if held(&error) => {
                if started.elapsed() >= wait {
                    return Err(format!(
                        "cannot replace `{}`: a program built before is still running from it. Stop it, such as the server it belongs to, and build again ({error})",
                        path.display()
                    ));
                }
                std::thread::sleep(Duration::from_millis(100).min(wait));
            }
            Err(error) => return Err(format!("cannot replace `{}`: {error}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io::Error;

    const PROGRAM: &str = "target/bin/main-routes.exe";

    #[test]
    fn a_program_that_ends_while_the_build_waits_is_replaced() {
        let asked = Cell::new(0);
        let freed = remove_when_free(Path::new(PROGRAM), WAIT, &|_| {
            asked.set(asked.get() + 1);
            if asked.get() < 3 { Err(Error::from(ErrorKind::PermissionDenied)) } else { Ok(()) }
        }, &|_| true);
        assert_eq!((freed, asked.get()), (Ok(()), 3));
    }

    #[test]
    fn a_program_that_goes_on_running_is_named_with_what_to_do() {
        let refused = |_: &Path| Err(Error::from(ErrorKind::PermissionDenied));
        let said = remove_when_free(Path::new(PROGRAM), Duration::ZERO, &refused, &|_| true).unwrap_err();
        assert!(said.starts_with("cannot replace `target/bin/main-routes.exe`: a program built before is still running from it. Stop it"), "{said}");
        // A folder that may not be written is not a running program.
        let said = remove_when_free(Path::new(PROGRAM), WAIT, &refused, &|_| false).unwrap_err();
        assert!(said.starts_with("cannot replace `target/bin/main-routes.exe`: ") && !said.contains("running"), "{said}");
    }

    /// What the next test starts from a copy of this very binary: a program
    /// that runs until its input ends. A tool of the system's is not used,
    /// because not every system's goes on running from a copy.
    #[test]
    #[ignore = "started by a_running_program_gives_its_name_to_the_next"]
    fn a_program_that_runs_until_its_input_ends() {
        let _ = std::io::Read::read(&mut std::io::stdin(), &mut [0u8]);
    }

    /// The program is running: another is written under its name, which
    /// writing over its file is refused.
    #[cfg(unix)]
    #[test]
    fn a_running_program_gives_its_name_to_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("main_server");
        let this = std::env::current_exe().unwrap();
        std::fs::copy(&this, &program).unwrap();
        let mut running = std::process::Command::new(&program)
            .args(["--ignored", "--exact", "replaced_program::tests::a_program_that_runs_until_its_input_ends"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let replaced = make_way_for(&program).map(|()| std::fs::copy(&this, &program).map(|_| ()).map_err(|error| error.to_string()));
        let ended = running.try_wait().unwrap();
        let _ = running.kill();
        let _ = running.wait();
        assert_eq!((replaced, ended), (Ok(Ok(())), None), "the old program runs on, and the next has its name");
    }

    #[test]
    fn a_first_build_has_nothing_to_remove() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(make_way_for(&dir.path().join("main")), Ok(()));
    }
}
