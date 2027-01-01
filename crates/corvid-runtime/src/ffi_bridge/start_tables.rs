//! The check a built program makes before it does its work: every table
//! the program declares is in its database as declared. The questions and
//! the words are the runtime's (`TablePresence`), as under `corvid serve`
//! and the job workers, with the program's own name in the refusal. A
//! built server's runner asks before its server listens, a job runner
//! before it reads its job, and a program built with `corvid build` before
//! its entry agent runs ([`corvid_entry_check_tables`]), as `corvid run`
//! asks.
//!
//! Then, as there, the migrations in `migrations/` beside the program are
//! asked whether they hold every SQLite declaration
//! ([`DeclaredSchemas::start_refusal`]). They are read at each start, so a
//! migration written after the build counts.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::abi::CorvidString;
use crate::tables::{DeclaredSchemas, DeclaredTable, TablePresence};

/// What a program built with `corvid build` carries to ask about: every
/// table it declares and what its migrations must hold, written by the
/// build as JSON.
#[derive(serde::Deserialize)]
struct EntryTables {
    checked_tables: Vec<DeclaredTable>,
    declared_schemas: DeclaredSchemas,
}

/// The name a built program was started as, as its refusal names it: the
/// file, without a directory or an extension.
pub(super) fn started_as() -> Option<String> {
    std::env::args_os()
        .next()
        .as_deref()
        .map(std::path::Path::new)
        .and_then(|path| path.file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
}

/// A program built with `corvid build` asks about its tables before its
/// entry agent runs, as `corvid run` asks before it runs the program, and
/// ends with 1 and the refusal, under its own name, when one is missing,
/// behind its declaration or changed by hand.
///
/// # Safety
/// `tables` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_entry_check_tables(tables: CorvidString) -> i64 {
    // SAFETY: the caller promises `tables` is a live Corvid string.
    let tables: EntryTables = match serde_json::from_str(unsafe { tables.as_str() }) {
        Ok(tables) => tables,
        Err(error) => {
            say!("corvid: internal compiler error: the program's table list does not read: {error}");
            super::process_end::end_process(1)
        }
    };
    let program = started_as().unwrap_or_else(|| "this program".to_string());
    if let Some(refusal) = refusal(&tables.checked_tables, &tables.declared_schemas, &program) {
        say!("{refusal}");
        super::process_end::end_process(1)
    }
    0
}

/// What a library carries to ask about, kept by its declarations
/// ([`corvid_library_start_tables`]).
static LIBRARY_TABLES: std::sync::OnceLock<EntryTables> = std::sync::OnceLock::new();
/// Set once a library's tables have been found ready; never asked again.
static LIBRARY_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A library keeps the tables it declares and what its migrations must
/// hold, for the check its calls make until they are ready. The first
/// keeping counts. Returns 0.
///
/// # Safety
/// `tables` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_library_start_tables(tables: CorvidString) -> i64 {
    // SAFETY: the caller promises `tables` is a live Corvid string.
    match serde_json::from_str::<EntryTables>(unsafe { tables.as_str() }) {
        Ok(tables) => {
            let _ = LIBRARY_TABLES.set(tables);
        }
        Err(error) => {
            say!("corvid: internal compiler error: the library's table list does not read: {error}");
            super::process_end::end_process(1)
        }
    }
    0
}

/// The refusal a library's call returns while one of its tables is not in
/// its database as declared, under the library's file's name; `None` once
/// they are, and for a library that declares none. Asked after its runtime
/// has started, on each call until the answer is `None`.
pub(super) fn library_refusal() -> Option<String> {
    use std::sync::atomic::Ordering;
    if LIBRARY_READY.load(Ordering::Acquire) {
        return None;
    }
    let Some(tables) = LIBRARY_TABLES.get() else {
        return None;
    };
    let name = crate::catalog_c_api::current_library_path()
        .ok()
        .and_then(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this library".to_string());
    let refused = refusal(&tables.checked_tables, &tables.declared_schemas, &name);
    if refused.is_none() {
        LIBRARY_READY.store(true, Ordering::Release);
    }
    refused
}

/// Ask about `tables`: each database that could not be asked is named on
/// stderr, and the refusal naming `program` is returned when a table is
/// missing or behind its declaration, or when `declared` needs a change no
/// migration holds.
pub(super) fn refusal(tables: &[DeclaredTable], declared: &DeclaredSchemas, program: &str) -> Option<String> {
    if tables.is_empty() {
        return None;
    }
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let asked = tables.to_vec();
    let found = super::wait(&state.tokio_handle(), async move { TablePresence::of_tables(&runtime, &asked).await });
    for warning in found.warnings() {
        say!("{warning}");
    }
    if let Some(refusal) = found.refusal(program) {
        return Some(refusal);
    }
    match declared.start_refusal(program, std::path::Path::new("migrations")) {
        Ok(Some(refusal)) => return Some(refusal),
        Ok(None) => {}
        Err(error) => return Some(format!("`{program}` did not start: {error:#}")),
    }
    // Then whether each stored table is as declared: a hand edit to the
    // database passes the two questions above.
    let runtime = state.corvid_runtime();
    let (tables, declared, name) = (tables.to_vec(), declared.clone(), program.to_string());
    match super::wait(&state.tokio_handle(), async move { crate::tables::hand_edit_refusal(&runtime, &tables, &declared, &name).await }) {
        Ok(refusal) => refusal,
        Err(reason) => Some(format!("`{program}` did not start: {reason}")),
    }
}
