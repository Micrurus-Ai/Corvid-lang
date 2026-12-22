//! A built server that keeps nothing past its run makes a directory for
//! this run's sign-ins, approvals and CSRF secret. The server does not link
//! the runtime, so it asks its runner, with [`PRIVATE_DIR_ENV`] naming the
//! directory, to make it private through [`crate::private_dir::make`], the
//! one rule `corvid serve` and held uploads use: `0700` on Unix, and on
//! Windows an access list for the server's own user only.

/// The server sets it to the directory to make private; the runner makes
/// it so, exits 0, or says why not on its error stream and exits 1.
pub const PRIVATE_DIR_ENV: &str = "CORVID_MAKE_PRIVATE_DIR";

/// When the server asked for a private directory, make it and end the run.
pub(super) fn make_when_asked() {
    let Some(dir) = std::env::var_os(PRIVATE_DIR_ENV) else { return };
    super::state::not_a_run();
    match crate::private_dir::make(std::path::Path::new(&dir), "this run's sign-ins") {
        Ok(()) => super::process_end::end_process(0),
        Err(why) => {
            eprintln!("{why}");
            super::process_end::end_process(1)
        }
    }
}
