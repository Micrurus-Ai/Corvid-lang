//! A `Secret` column is sealed and opened alike by the interpreter and a
//! built program, through the runtime's one copy of the sealing
//! (`corvid_runtime::tables::sealed`). A row sealed by either engine is
//! opened by the other; a sealed value moved to another row or column
//! opens on neither, with the same words; a key that is missing or not 32
//! bytes is refused by name on both without quoting it; and rows a built
//! program sealed are moved to a new key by `corvid migrate rekey` and
//! read by a built program afterwards. The database holds only
//! ciphertext, and a built binary frees what it made.

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, native_ability, run_ir_with_runtime};
use corvid_runtime::Runtime;

#[path = "support/table_engines.rs"]
mod table_engines;
use table_engines::TestDatabase;

/// The secrets the programs store, read from the environment by
/// `secret(name)`. Each test names its own data key: tests run in
/// parallel and share the environment.
const TOKEN: &str = "CORVID_TEST_NATIVE_SEALED_TOKEN";
const BACKUP: &str = "CORVID_TEST_NATIVE_SEALED_BACKUP";
const TOKEN_TEXT: &str = "sk_live_native_ada_7Qz";
const BACKUP_TEXT: &str = "sk_live_native_bo_backup";

fn set_tokens() {
    std::env::set_var(TOKEN, TOKEN_TEXT);
    std::env::set_var(BACKUP, BACKUP_TEXT);
}

fn program(settings: &str, key: &str, main: &str) -> String {
    format!(
        r#"import "std:secrets" use secret

database billing:
{settings}
    encryption: {key}

table Customer:
    key id: Int
    name: String
    stripe_key: Secret
    backup_key: Option<Secret>

agent shown(answer: Result<String, String>) -> String:
    return match answer:
        Ok(text) -> text
        Err(problem) -> "error: " + problem

agent same(equal: Bool) -> String:
    if equal:
        return "same"
    return "differs"

{main}"#
    )
}

fn key_named(name: &str) -> String {
    format!("key(secret(\"{name}\"))")
}

/// Stores Ada with no backup key and Bo with one; the answers are the
/// rows read back from the write, so a sealed column is opened there too.
const WRITE: &str = r#"agent put(id: Int, name: String) -> Result<String, String>:
    key = secret("CORVID_TEST_NATIVE_SEALED_TOKEN")?
    return match Customer.insert(Customer(id, name, key, None)):
        Ok(kept) -> Ok(kept.name + " " + same(kept.stripe_key == key))
        Err(_) -> Ok("conflict")

agent put_with_backup(id: Int, name: String) -> Result<String, String>:
    key = secret("CORVID_TEST_NATIVE_SEALED_TOKEN")?
    backup = secret("CORVID_TEST_NATIVE_SEALED_BACKUP")?
    return match Customer.insert(Customer(id, name, key, Some(backup))):
        Ok(kept) -> Ok(kept.name + " " + same(kept.stripe_key == key))
        Err(_) -> Ok("conflict")

agent main() -> String:
    return shown(put(1, "Ada")) + " | " + shown(put_with_backup(2, "Bo"))
"#;

const WRITTEN: &str = "Ada same | Bo same";

/// Reads both rows with `get`, a missing one, and every row with a query.
const READ: &str = r#"agent backup_of(stored: Option<Secret>, expected: Secret) -> String:
    return match stored:
        Some(found) -> same(found == expected)
        None -> "none"

agent holds(id: Int) -> Result<String, String>:
    key = secret("CORVID_TEST_NATIVE_SEALED_TOKEN")?
    backup = secret("CORVID_TEST_NATIVE_SEALED_BACKUP")?
    return match Customer.get(id):
        Some(c) -> Ok(c.name + " " + same(c.stripe_key == key) + " " + backup_of(c.backup_key, backup))
        None -> Ok("absent")

agent main() -> String:
    rows = Customer.where(fn (c) -> c.name != "").length()
    return shown(holds(1)) + " | " + shown(holds(2)) + " | " + shown(holds(3)) + " | rows " + rows.to_string()
"#;

const READ_BACK: &str = "Ada same none | Bo same same | absent | rows 2";

/// One run on the interpreter: its answer, or the error it stopped with.
async fn on_the_interpreter(source: &str) -> Result<String, String> {
    let ir = compile_to_ir(source).unwrap_or_else(|d| panic!("{d:#?}"));
    run_ir_with_runtime(&ir, Some("main"), vec![], &Runtime::builder().build())
        .await
        .map(|value| match value {
            corvid_vm::Value::String(text) => text.to_string(),
            other => panic!("main answers text, not {other:?}"),
        })
        .map_err(|error| error.to_string())
}

/// One run of `source` built as native code: whether it succeeded, its
/// output and its error stream. A run that succeeds frees what it made.
/// It starts where the migration that made `database`'s tables is, as a
/// built program checks its tables at start.
fn built(database: &TestDatabase, source: &str) -> (bool, String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    database.write_migration_in(source, dir.path());
    let path = dir.path().join("main.cor");
    std::fs::write(&path, source).expect("write the program");
    let ir = compile_to_ir_with_config_at_path(source, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary"))
        .current_dir(dir.path())
        .env("CORVID_DEBUG_ALLOC", "1")
        .output()
        .expect("runs");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if output.status.success() {
        let count = |name: &str| -> i64 {
            stderr.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).unwrap_or_else(|| panic!("no {name} in {stderr}")).trim().parse().unwrap()
        };
        assert_eq!(count("ALLOCS"), count("RELEASES"), "a built run frees what it made: {stderr}");
    }
    (output.status.success(), String::from_utf8_lossy(&output.stdout).trim().to_string(), stderr)
}

/// The `stripe_key` column of row `id` as the database stores it.
async fn stored_column(database: &TestDatabase, id: i64) -> String {
    match database {
        TestDatabase::Sqlite { path, .. } => rusqlite::Connection::open(path)
            .unwrap()
            .query_row("SELECT stripe_key FROM Customer WHERE id = ?1", [id], |row| row.get(0))
            .unwrap(),
        TestDatabase::Postgres { client, .. } => {
            client.query_one(r#"SELECT stripe_key::text FROM "Customer" WHERE id = $1"#, &[&id]).await.unwrap().get(0)
        }
    }
}

/// Run `sql` on the test database, written for both engines with the
/// table's name quoted.
async fn run_sql(database: &TestDatabase, sql: &str) {
    match database {
        TestDatabase::Sqlite { path, .. } => rusqlite::Connection::open(path).unwrap().execute_batch(sql).unwrap(),
        TestDatabase::Postgres { client, .. } => client.batch_execute(sql).await.unwrap(),
    }
}

fn assert_sealed(stored: &str, label: &str) {
    assert!(stored.starts_with("corvid:v1:"), "{label}: stored as {stored}");
    assert!(!stored.contains(TOKEN_TEXT) && !stored.contains("sk_live"), "{label}: the database holds ciphertext");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_row_sealed_by_either_engine_is_opened_by_the_other() {
    const KEY: &str = "CORVID_TEST_NATIVE_SEALED_KEY_EITHER";
    std::env::set_var(KEY, corvid_crypto::DataKey::generate_base64().unwrap());
    set_tokens();
    // Sealed by the interpreter, opened by a built program.
    for database in TestDatabase::every_engine().await {
        let label = format!("interpreter then built, {}", database.label());
        let write = program(&database.settings(), &key_named(KEY), WRITE);
        database.create_tables(&write).await;
        assert_eq!(on_the_interpreter(&write).await.as_deref(), Ok(WRITTEN), "{label}");
        assert_sealed(&stored_column(&database, 1).await, &label);
        let (ok, stdout, stderr) = built(&database, &program(&database.settings(), &key_named(KEY), READ));
        assert!(ok, "{label}: {stderr}");
        assert_eq!(stdout, READ_BACK, "{label}");
        database.finish().await;
    }
    // Sealed by a built program, opened by the interpreter and by a built
    // program.
    for database in TestDatabase::every_engine().await {
        let label = format!("built then interpreter, {}", database.label());
        let write = program(&database.settings(), &key_named(KEY), WRITE);
        database.create_tables(&write).await;
        let (ok, stdout, stderr) = built(&database, &write);
        assert!(ok, "{label}: {stderr}");
        assert_eq!(stdout, WRITTEN, "{label}");
        assert_sealed(&stored_column(&database, 1).await, &label);
        let read = program(&database.settings(), &key_named(KEY), READ);
        assert_eq!(on_the_interpreter(&read).await.as_deref(), Ok(READ_BACK), "{label}");
        let (ok, stdout, stderr) = built(&database, &read);
        assert!(ok, "{label}: {stderr}");
        assert_eq!(stdout, READ_BACK, "{label}");
        database.finish().await;
    }
}

/// A sealed value is bound to its table, column and row: copied to another
/// row, or to another column of its row, it opens on neither engine, and
/// both say so with the same words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sealed_value_moved_to_another_row_or_column_opens_on_neither_engine() {
    const KEY: &str = "CORVID_TEST_NATIVE_SEALED_KEY_MOVED";
    std::env::set_var(KEY, corvid_crypto::DataKey::generate_base64().unwrap());
    set_tokens();
    let moves = [
        ("another row", r#"UPDATE "Customer" SET stripe_key = (SELECT stripe_key FROM "Customer" WHERE id = 2) WHERE id = 1;"#),
        ("another column", r#"UPDATE "Customer" SET stripe_key = backup_key WHERE id = 2;"#),
    ];
    for (moved, sql) in moves {
        for database in TestDatabase::every_engine().await {
            let label = format!("{moved}, {}", database.label());
            let write = program(&database.settings(), &key_named(KEY), WRITE);
            database.create_tables(&write).await;
            assert_eq!(on_the_interpreter(&write).await.as_deref(), Ok(WRITTEN), "{label}");
            run_sql(&database, sql).await;
            let read = program(&database.settings(), &key_named(KEY), READ);
            let refused = on_the_interpreter(&read).await.expect_err("the interpreter refuses a moved value");
            assert!(refused.contains("column `stripe_key` of table `Customer`: "), "{label}: {refused}");
            let (ok, _, stderr) = built(&database, &read);
            assert!(!ok, "{label}: a built program refuses a moved value");
            let words = refused.split("column `stripe_key` of table `Customer`: ").nth(1).expect("the cause");
            let words = words.lines().next().unwrap_or(words).trim();
            assert!(
                stderr.contains(&format!("column `stripe_key` of table `Customer`: {words}")),
                "{label}: a built program says what the interpreter says, `{words}`: {stderr}"
            );
            database.finish().await;
        }
    }
}

/// A data key that is not set, or is not 32 bytes, is refused by its
/// secret's name on both engines, and the key is never quoted.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_missing_or_short_key_is_refused_by_name_on_both_without_quoting_it() {
    const MISSING: &str = "CORVID_TEST_NATIVE_SEALED_KEY_MISSING";
    const SHORT: &str = "CORVID_TEST_NATIVE_SEALED_KEY_SHORT";
    std::env::remove_var(MISSING);
    std::env::set_var(SHORT, "dG9vLXNob3J0");
    set_tokens();
    for (key, expected) in [(MISSING, "not set"), (SHORT, "32")] {
        let database = TestDatabase::sqlite();
        let write = program(&database.settings(), &key_named(key), WRITE);
        database.create_tables(&write).await;
        let interpreted = on_the_interpreter(&write).await;
        let (ok, stdout, stderr) = built(&database, &write);
        let interpreted_text = match &interpreted {
            Ok(answer) => answer.clone(),
            Err(problem) => problem.clone(),
        };
        let built_text = format!("{stdout}\n{stderr}");
        assert!(interpreted.is_err() && !ok, "{key}: both engines stop: {interpreted:?} / {built_text}");
        for (engine, text) in [("interpreter", &interpreted_text), ("built", &built_text)] {
            assert!(text.contains(key) && text.contains(expected), "{key} on the {engine}: {text}");
            assert!(!text.contains("dG9vLXNob3J0"), "{key} on the {engine} quotes the key: {text}");
        }
        database.finish().await;
    }
}

/// Rows a built program sealed under a key being rotated away from are
/// sealed again under the new one by `corvid migrate rekey`, after which a
/// built program with only the new key reads every row.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rows_a_built_program_sealed_are_rekeyed_and_read_by_a_built_program() {
    const OLD: &str = "CORVID_TEST_NATIVE_SEALED_KEY_OLD";
    const NEW: &str = "CORVID_TEST_NATIVE_SEALED_KEY_NEW";
    std::env::set_var(OLD, corvid_crypto::DataKey::generate_base64().unwrap());
    std::env::set_var(NEW, corvid_crypto::DataKey::generate_base64().unwrap());
    set_tokens();
    let new_id = corvid_crypto::DataKey::from_base64(&std::env::var(NEW).unwrap()).unwrap().id().to_string();
    for database in TestDatabase::every_engine().await {
        let label = database.label();
        let write = program(&database.settings(), &key_named(OLD), WRITE);
        database.create_tables(&write).await;
        let (ok, stdout, stderr) = built(&database, &write);
        assert!(ok && stdout == WRITTEN, "{label}: {stdout} {stderr}");

        let rotating = program(&database.settings(), &format!("key(secret(\"{NEW}\"), previous: secret(\"{OLD}\"))"), READ);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("billing.cor");
        std::fs::write(&path, &rotating).unwrap();
        let (ir, tables) = corvid_driver::sealed_tables(&rotating, &path).unwrap_or_else(|e| panic!("{e:#?}"));
        let runtime = Runtime::builder().build();
        let outcome = corvid_vm::rekey_table(&ir, &runtime, &tables[0], 10, false).await.unwrap();
        assert_eq!(outcome, corvid_vm::RekeyOutcome::Done { sealed_again: 2, changed_meanwhile: 0 }, "{label}");
        for id in 1..=2 {
            assert_eq!(corvid_crypto::DataKey::sealed_key_id(&stored_column(&database, id).await).unwrap(), new_id, "{label}: row {id}");
        }

        let (ok, stdout, stderr) = built(&database, &program(&database.settings(), &key_named(NEW), READ));
        assert!(ok, "{label}: {stderr}");
        assert_eq!(stdout, READ_BACK, "{label}");
        database.finish().await;
    }
}

/// A key made by `decode_base64_after` holds bytes and no text, so it is
/// not stored: both engines refuse it with the same sentence, and nothing
/// is written.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_decoded_key_is_refused_alike_and_nothing_is_stored() {
    const KEY: &str = "CORVID_TEST_NATIVE_SEALED_KEY_DECODED";
    const ENCODED: &str = "CORVID_TEST_NATIVE_SEALED_ENCODED";
    std::env::set_var(KEY, corvid_crypto::DataKey::generate_base64().unwrap());
    std::env::set_var(ENCODED, "c2VjcmV0LWJ5dGVz");
    let main = r#"agent put_decoded() -> Result<String, String>:
    encoded = secret("CORVID_TEST_NATIVE_SEALED_ENCODED")?
    decoded = encoded.decode_base64_after("")?
    return match Customer.insert(Customer(1, "Ada", decoded, None)):
        Ok(kept) -> Ok(kept.name)
        Err(_) -> Ok("conflict")

agent main() -> String:
    return shown(put_decoded())
"#;
    let sentence = "column `stripe_key` of table `Customer`: a decoded key is not stored; store the secret's text it was decoded from";
    let database = TestDatabase::sqlite();
    let source = program(&database.settings(), &key_named(KEY), main);
    database.create_tables(&source).await;
    let refused = on_the_interpreter(&source).await.expect_err("the interpreter refuses a decoded key");
    assert!(refused.contains(sentence), "{refused}");
    let (ok, _, stderr) = built(&database, &source);
    assert!(!ok && stderr.contains(sentence), "a built program refuses it alike: {stderr}");
    let TestDatabase::Sqlite { path, .. } = &database else { unreachable!() };
    let rows: i64 = rusqlite::Connection::open(path).unwrap().query_row("SELECT COUNT(*) FROM Customer", [], |row| row.get(0)).unwrap();
    assert_eq!(rows, 0, "nothing is stored");
    database.finish().await;
}
