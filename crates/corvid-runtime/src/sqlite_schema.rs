//! The one way a SQLite store Corvid keeps is made and brought up to date.
//!
//! On a built server every request is a process of its own, so the first
//! requests after a start, or after an upgrade, can open the same store at
//! the same moment. A store that checks for a column and then adds it
//! outside a transaction lets two of them both see it missing; the second
//! `alter table` fails, and its request with it. [`prepare`] makes the store
//! inside one immediate transaction, with a busy timeout, so one opener at
//! a time makes it and the next finds it made.

use rusqlite::{params, Connection};

/// How long an opener waits for another to finish making the store.
pub const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Make and bring up to date the store on `conn` with `make`, one opener at
/// a time: in an immediate transaction, committed when `make` succeeds and
/// rolled back when it fails.
pub fn prepare<T>(
    conn: &Connection,
    make: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.execute_batch("begin immediate")?;
    match make(conn) {
        Ok(made) => {
            conn.execute_batch("commit")?;
            Ok(made)
        }
        Err(error) => {
            let _ = conn.execute_batch("rollback");
            Err(error)
        }
    }
}

/// Whether `table` has `column`.
pub fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    conn.prepare("select 1 from pragma_table_info(?1) where name = ?2")?
        .exists(params![table, column])
}

/// Add `column`, declared as `declaration` (`text`, `integer not null
/// default 1`), to `table` when a store made before it lacks it. Called
/// inside [`prepare`], so no other opener adds it at the same time.
pub fn add_column_if_missing(
    conn: &Connection,
    table: &str,
    column: &str,
    declaration: &str,
) -> rusqlite::Result<()> {
    if !has_column(conn, table, column)? {
        conn.execute_batch(&format!(
            "alter table {table} add column {column} {declaration}"
        ))?;
    }
    Ok(())
}

/// For a store's own test: open the store at `path` from eight threads at
/// once, twenty times from nothing and twenty times from a store `earlier`
/// left as an earlier release left it, and say what failed.
#[cfg(test)]
pub(crate) fn opened_at_once_from_many_places<E: std::fmt::Debug + Send>(
    earlier: impl Fn(&std::path::Path),
    open: impl Fn(&std::path::Path) -> Result<(), E> + Sync,
) -> Vec<String> {
    let mut failed = Vec::new();
    for round in 0..40 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.sqlite");
        if round % 2 == 1 {
            earlier(&path);
        }
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            let opened: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        open(&path)
                    })
                })
                .collect();
            for opened in opened {
                if let Err(error) = opened.join().unwrap() {
                    failed.push(format!("{error:?}"));
                }
            }
        });
    }
    failed
}

/// For a store's own test: the store at `path` as a release before
/// `columns` were added left it, made by `open` and with those columns
/// (and the `indexes` over them) taken away again.
#[cfg(test)]
pub(crate) fn as_before<E: std::fmt::Debug>(
    path: &std::path::Path,
    open: impl FnOnce(&std::path::Path) -> Result<(), E>,
    indexes: &[&str],
    columns: &[(&str, &str)],
) {
    open(path).unwrap();
    let conn = Connection::open(path).unwrap();
    for index in indexes {
        conn.execute_batch(&format!("drop index {index}")).unwrap();
    }
    for (table, column) in columns {
        conn.execute_batch(&format!("alter table {table} drop column {column}"))
            .unwrap();
        assert!(!has_column(&conn, table, column).unwrap());
    }
}

#[cfg(test)]
mod every_store_opens_at_once;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_is_added_once_and_a_failure_changes_nothing() {
        let conn = Connection::open_in_memory().unwrap();
        prepare(&conn, |conn| conn.execute_batch("create table t (a text)")).unwrap();
        prepare(&conn, |conn| add_column_if_missing(conn, "t", "b", "text")).unwrap();
        prepare(&conn, |conn| add_column_if_missing(conn, "t", "b", "text")).unwrap();
        assert!(has_column(&conn, "t", "b").unwrap());
        let failed = prepare(&conn, |conn| {
            add_column_if_missing(conn, "t", "c", "text")?;
            conn.execute_batch("this is not sql")
        });
        assert!(failed.is_err());
        assert!(
            !has_column(&conn, "t", "c").unwrap(),
            "a failed preparation is rolled back"
        );
    }
}
