//! What a built program, library or runner was made for, from the mark
//! its build put in it, and the one decision of which test switches it
//! honours.
//!
//! A build for tests emits one call, `corvid_built_for_tests(quiet)`,
//! where what it makes starts and before its runtime is built. A plain
//! build emits none, so a plain program honours no test switch: started
//! with one set, it refuses to start and names it
//! (`crate::test_switches`). The mark comes from the code, so neither the
//! environment nor a file beside the binary can give a plain build one.

use crate::test_switches::{self, Honoured, MadeFor};
use std::sync::atomic::{AtomicBool, Ordering};

/// Set by the mark: the build was made for tests.
static FOR_TESTS: AtomicBool = AtomicBool::new(false);
/// Set by the mark of a runner whose parent says which switches are on:
/// it keeps that line to itself.
static QUIET: AtomicBool = AtomicBool::new(false);

/// The mark a build for tests emits where what it makes starts. `quiet`
/// is nonzero in a runner, whose parent says the line.
#[no_mangle]
pub extern "C" fn corvid_built_for_tests(quiet: i64) {
    QUIET.store(quiet != 0, Ordering::Release);
    FOR_TESTS.store(true, Ordering::Release);
}

/// Whether what is running was built for tests.
pub fn built_for_tests() -> bool {
    FOR_TESTS.load(Ordering::Acquire)
}

/// The switches this built program honours, decided from its mark and its
/// environment, with the line said as it starts; or its refusal to start,
/// as the line it prints before it stops.
pub(super) fn honoured() -> Result<Honoured, String> {
    let honoured = test_switches::decide(&MadeFor::built_program(built_for_tests())).map_err(|refusal| format!("corvid: {refusal}"))?;
    if !QUIET.load(Ordering::Acquire) {
        honoured.say_line_once();
    }
    Ok(honoured)
}
