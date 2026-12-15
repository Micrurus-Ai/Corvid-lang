//! Leaving a new board ready to serve
//! (`docs/proposals/two-commands-to-the-board.md`).
//!
//! `corvid new board` used to print four commands to run before the board
//! could be seen. It now runs the two that prepare the project, in the new
//! project: `corvid migrate up`, which makes the project's local database
//! from the project's own migration files, and the seed, which adds the
//! cards the board starts with.
//!
//! They are run as commands, by the `corvid` that is running, so there is
//! one copy of what each does: the one a person runs by hand. If either
//! fails the project is still made, and the caller prints the commands.

use std::path::Path;
use std::process::Command;

/// The commands that prepare a new board, each as a person types it after
/// `corvid`. Printed as the steps to run by hand when one of them fails.
pub(crate) const STEPS: [&[&str]; 2] = [&["migrate", "up"], &["run", "src/main.cor", "--target", "interp"]];

/// Run [`STEPS`] in `project`. The error names the step that failed and
/// what it said.
pub(crate) fn prepare(project: &Path) -> Result<(), String> {
    let corvid = std::env::current_exe().map_err(|error| format!("could not find the running `corvid`: {error}"))?;
    for step in STEPS {
        let written = format!("corvid {}", step.join(" "));
        let ran = Command::new(&corvid)
            .args(step)
            .current_dir(project)
            .output()
            .map_err(|error| format!("`{written}` could not be started: {error}"))?;
        if !ran.status.success() {
            let said = format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
            return Err(format!("`{written}` failed:\n{}", said.trim()));
        }
    }
    Ok(())
}
