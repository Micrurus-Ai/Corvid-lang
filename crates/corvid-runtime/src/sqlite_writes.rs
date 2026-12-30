//! The one way a SQLite store Corvid keeps takes its turn to write.
//!
//! A store's file is written by one connection at a time. On a built
//! server every request is a process of its own, and two servers may share
//! one data directory, so a store's writers are often separate connections
//! to the same file. Two rules make each of them wait its turn and not be
//! refused:
//!
//! - **A connection waits.** Without a wait, SQLite answers "database is
//!   locked" the moment another connection is writing. [`wait_for_turn`]
//!   gives a connection [`BUSY_TIMEOUT`] to wait in. (`rusqlite` gives
//!   every connection it opens the same five seconds, so a store that has
//!   not called it waits too; calling it says so in Corvid's own source.)
//! - **A write takes its turn before it reads.** A transaction that reads
//!   and then writes holds a read lock when it asks for the write. If
//!   another connection is writing by then, SQLite cannot let either wait
//!   for the other, so it refuses the write at once, whatever the wait.
//!   [`begin`] takes the write when the transaction begins (`begin
//!   immediate`), where the wait applies and nothing has been read yet.
//!
//! A writer that still finds the store busy after the whole wait (a disk
//! stalled for longer, a process stopped while writing) is told so:
//! [`is_busy`] tells that failure from every other, so a caller can say
//! that nothing was written and the same thing can be tried again.
//!
//! The journal stays SQLite's rollback journal, not a write-ahead log. A
//! log would not shorten a writer's wait for another writer, which is what
//! this file is about. It keeps two more files beside each store that a
//! copy of the store must include, it does not work in a folder on a
//! network, and a built server, which opens and closes the store in every
//! request, would fold the log back into the store at almost every close.

use rusqlite::{Connection, Transaction, TransactionBehavior};

/// How long a connection waits for another to finish writing.
pub const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Make `conn` wait for another connection's write, for [`BUSY_TIMEOUT`],
/// before it is told the store is busy. A store made by
/// `crate::sqlite_schema::prepare` calls it there.
pub fn wait_for_turn(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT)
}

/// Begin a transaction that writes: the write is taken now, waiting for
/// another connection's, so nothing the transaction reads can be changed
/// before it writes and its write is never refused for having read first.
/// Dropped without a commit, it is rolled back.
pub fn begin(conn: &mut Connection) -> rusqlite::Result<Transaction<'_>> {
    conn.transaction_with_behavior(TransactionBehavior::Immediate)
}

/// [`begin`] for a connection held by reference. The caller must not begin
/// a second transaction on it before this one ends.
pub fn begin_on(conn: &Connection) -> rusqlite::Result<Transaction<'_>> {
    Transaction::new_unchecked(conn, TransactionBehavior::Immediate)
}

/// Begin a transaction that only reads, so that several reads see the
/// store at one moment. It takes no turn to write and must not write: a
/// write in it is the read-then-write SQLite refuses without waiting.
pub fn begin_reading(conn: &mut Connection) -> rusqlite::Result<Transaction<'_>> {
    conn.transaction_with_behavior(TransactionBehavior::Deferred)
}

/// Whether `error` says another connection held the store for longer than
/// this one waits. Nothing was written by the statement that failed.
pub fn is_busy(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy)
}

/// For a test: whether a step asked at `asked` and refused just now can
/// have waited its whole turn. A refusal that came sooner was not let wait,
/// which is the fault this file removes. One that came after the whole wait
/// met a disk too slow for that many writers, which a test on a loaded
/// machine must not take for the fault.
#[cfg(test)]
pub(crate) fn waited_its_turn(asked: std::time::Instant) -> bool {
    asked.elapsed() >= BUSY_TIMEOUT
}

/// For a store's own test: write the store at one path from `places`
/// connections at once, each opened by `open` and each writing `writes`
/// times with `write` (given the connection's place and the number of the
/// write), and say what failed. A store whose writers wait their turn
/// fails nothing.
///
/// A write refused only after the whole wait ([`waited_its_turn`]) is sent
/// again, as its caller would send it, up to three more times; `write` is
/// therefore a step that can be repeated.
#[cfg(test)]
pub(crate) fn written_at_once_from_many_places<S, E: std::fmt::Debug>(
    places: usize,
    writes: usize,
    path: &std::path::Path,
    open: impl Fn(&std::path::Path) -> Result<S, E> + Sync,
    write: impl Fn(&S, usize, usize) -> Result<(), E> + Sync,
) -> Vec<String> {
    let start = std::sync::Barrier::new(places);
    std::thread::scope(|scope| {
        let writers: Vec<_> = (0..places)
            .map(|place| {
                let (start, open, write) = (&start, &open, &write);
                scope.spawn(move || {
                    let opened = open(path);
                    start.wait();
                    let store = match opened {
                        Ok(store) => store,
                        Err(error) => return vec![format!("place {place} could not open: {error:?}")],
                    };
                    (0..writes)
                        .filter_map(|n| {
                            for _ in 0..3 {
                                let asked = std::time::Instant::now();
                                match write(&store, place, n) {
                                    Ok(()) => return None,
                                    Err(_) if waited_its_turn(asked) => {}
                                    Err(error) => return Some(format!("place {place}, write {n}, refused after {:?}: {error:?}", asked.elapsed())),
                                }
                            }
                            write(&store, place, n).err().map(|error| format!("place {place}, write {n}, refused after four whole waits: {error:?}"))
                        })
                        .collect()
                })
            })
            .collect();
        writers.into_iter().flat_map(|writer| writer.join().unwrap()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(path: &std::path::Path) -> rusqlite::Result<Connection> {
        let conn = Connection::open(path)?;
        wait_for_turn(&conn)?;
        conn.execute_batch("create table if not exists counted (id integer primary key, n integer not null); insert or ignore into counted values (1, 0);")?;
        Ok(conn)
    }

    fn count(conn: &Connection) -> i64 {
        conn.query_row("select n from counted where id = 1", [], |row| row.get(0)).unwrap()
    }

    /// Read the count, then write it one higher, in `tx`.
    fn add_one(tx: Transaction<'_>) -> rusqlite::Result<()> {
        let n: i64 = tx.query_row("select n from counted where id = 1", [], |row| row.get(0))?;
        tx.execute("update counted set n = ?1 where id = 1", [n + 1])?;
        tx.commit()
    }

    #[test]
    fn a_write_that_reads_first_waits_its_turn_and_loses_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite");
        let failed = written_at_once_from_many_places(8, 10, &path, store, |conn, _, _| add_one(begin_on(conn)?));
        assert_eq!(failed, Vec::<String>::new());
        assert_eq!(count(&store(&path).unwrap()), 8 * 10, "every write is counted");
    }

    /// Why [`begin`] exists: the same write begun without taking its turn
    /// is refused at once, with the whole wait still ahead of it, when
    /// another connection has begun writing since it read.
    #[test]
    fn a_write_that_reads_before_taking_its_turn_is_refused_without_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite");
        let (reader, writer) = (store(&path).unwrap(), store(&path).unwrap());
        let read_first = reader.unchecked_transaction().unwrap();
        assert_eq!(read_first.query_row("select n from counted where id = 1", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
        let writing = begin_on(&writer).unwrap();
        writing.execute("update counted set n = 7 where id = 1", []).unwrap();
        let asked = std::time::Instant::now();
        let refused = read_first.execute("update counted set n = 1 where id = 1", []).unwrap_err();
        assert!(is_busy(&refused), "{refused}");
        assert!(asked.elapsed() < BUSY_TIMEOUT / 2, "it did not wait: {:?}", asked.elapsed());
    }

    #[test]
    fn a_store_held_past_the_wait_is_told_apart_from_another_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite");
        let (held, waiting) = (store(&path).unwrap(), store(&path).unwrap());
        waiting.busy_timeout(std::time::Duration::ZERO).unwrap();
        let holding = begin_on(&held).unwrap();
        let busy = begin_on(&waiting).map(|_| ()).unwrap_err();
        assert!(is_busy(&busy), "{busy}");
        drop(holding);
        begin_on(&waiting).unwrap();
        let other = waiting.execute_batch("this is not sql").unwrap_err();
        assert!(!is_busy(&other), "{other}");
    }

    /// Every transaction a store begins is begun by this file, so each
    /// says whether it writes ([`begin`], [`begin_on`]) or only reads
    /// ([`begin_reading`]), and none is the plain transaction that reads,
    /// then writes, and is refused without waiting.
    #[test]
    fn no_store_begins_a_transaction_of_its_own() {
        fn sources(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    sources(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    found.push(path);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        assert!(files.len() > 100, "the runtime's sources were not found under {}", src.display());
        let own_ways = [".transaction()", "transaction_with_behavior(", "unchecked_transaction("];
        let begun_elsewhere: Vec<String> = files
            .iter()
            .filter(|file| !file.ends_with("sqlite_writes.rs"))
            .flat_map(|file| {
                let text = std::fs::read_to_string(file).unwrap();
                let name = file.strip_prefix(&src).unwrap().display().to_string().replace('\\', "/");
                text.lines()
                    .enumerate()
                    .filter(|(_, line)| own_ways.iter().any(|way| line.contains(way)))
                    .map(|(at, _)| format!("{name}:{}", at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(begun_elsewhere, Vec::<String>::new(), "begin these with `crate::sqlite_writes::begin` (or `begin_reading`, for one that only reads)");
    }
}

#[cfg(test)]
mod every_store_is_written_at_once;
