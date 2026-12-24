//! A key the table numbers (`key id: Int numbered`) means the same on
//! SQLite and on PostgreSQL, on the interpreter and in a built program:
//! `add` answers the row with the number the database gave it, a number is
//! never given twice (not after a delete, and not after a row refused for
//! a `unique` value, which uses one up on both engines), rows added inside
//! an `atomic:` block are numbered in order, and a table made before its
//! key was `numbered` is refused by name.
//!
//! The PostgreSQL half runs when `CORVID_TEST_POSTGRES_URL` is set, as in
//! the CI job that runs the table tests on PostgreSQL.

#[path = "support/both_engines.rs"]
mod engines;
use engines::{built, interpreted};

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// The board's database and tables; `key` is how each key is declared.
fn tables(settings: &str, key: &str) -> String {
    format!(
        "database board:\n{settings}\n\n\
         table Card in board:\n    {key}\n    title: String\n    column: String\n    unique title\n\n\
         table Note in board:\n    {key}\n    text: String\n"
    )
}

fn board(settings: &str) -> String {
    format!(
        "{}\n\
         agent added(title: String) -> String:\n    return match Card.add(title, \"To do\"):\n        Ok(card) -> \"card \" + card.id.to_string()\n        Err(Taken(holder)) -> \"taken by card \" + holder.id.to_string()\n\n\
         agent removed(id: Int) -> String:\n    for card in Card.where(fn (c) -> c.id == id):\n        gone = Card.delete(card)\n    return \"removed \" + id.to_string()\n\n\
         agent cards() -> String:\n    ids = \"\"\n    for card in Card.where(fn (c) -> c.id > 0):\n        ids = ids + card.id.to_string() + \" \"\n    return ids.trim()\n\n\
         agent noted_together() -> String:\n    ids = \"\"\n    atomic:\n        first = Note.add(\"one\")\n        second = Note.add(\"two\")\n        ids = first.id.to_string() + \" and \" + second.id.to_string()\n    return ids\n",
        tables(settings, "key id: Int numbered")
    )
}

/// Each step is its own run of the program against the same database, so
/// the table carries its numbering from one run to the next.
fn steps() -> Vec<(&'static str, &'static str)> {
    vec![
        ("added(\"Design\")", "card 1"),
        ("added(\"Write\")", "card 2"),
        ("removed(2)", "removed 2"),
        // The deleted card's number is not given again.
        ("added(\"Ship\")", "card 3"),
        // Refused for its `unique` title; the number it was given is used up.
        ("added(\"Design\")", "taken by card 1"),
        ("added(\"Test\")", "card 5"),
        ("cards()", "1 3 5"),
        ("noted_together()", "1 and 2"),
        ("noted_together()", "3 and 4"),
    ]
}

async fn run_steps(database: &TestDatabase, on_the_interpreter: bool) {
    let source = board(&database.settings());
    database.create_tables(&source).await;
    for (call, expected) in steps() {
        let step = format!("{source}\nagent main() -> String:\n    return {call}\n");
        let answer = if on_the_interpreter { interpreted(&step).await } else { built(&step) };
        let tier = if on_the_interpreter { "on the interpreter" } else { "built" };
        assert_eq!(answer.as_deref(), Ok(expected), "{call} {tier}, {}", database.label());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_number_is_never_given_twice_on_either_engine() {
    for database in TestDatabase::every_engine().await {
        run_steps(&database, true).await;
        database.finish().await;
    }
    for database in TestDatabase::every_engine().await {
        run_steps(&database, false).await;
        database.finish().await;
    }
}

/// A table made before its key was `numbered` would give a deleted row's
/// number again, so the first `add` is refused with what to do, on both
/// engines and both tiers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_table_made_before_its_key_was_numbered_is_refused_by_name() {
    for on_the_interpreter in [true, false] {
        for database in TestDatabase::every_engine().await {
            let numbered = board(&database.settings());
            database.create_tables(&tables(&database.settings(), "key id: Int")).await;
            let step = format!("{numbered}\nagent main() -> String:\n    return added(\"Design\")\n");
            let answer = if on_the_interpreter { interpreted(&step).await } else { built(&step) };
            assert!(
                answer.as_ref().is_err_and(|stop| stop.contains("table `Card` was created before its key was declared `numbered`")),
                "{} {}: {answer:?}",
                if on_the_interpreter { "on the interpreter" } else { "built" },
                database.label()
            );
            database.finish().await;
        }
    }
}
