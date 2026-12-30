//! `corvid migrate plan --in-its-own-schema` plans a PostgreSQL program's
//! next migration in the program's own database, which holds its data,
//! inside a schema the plan creates and the rollback removes.
//!
//! Every test runs in the weakest configuration: an installed extension
//! lives in `public`, beside the live tables, so `public` is on the
//! planning `search_path` and an unqualified name can reach a live table.
//! Each compares the database before and after: its schemas, every
//! table's rows and every sequence's last value.
//!
//! They need `CORVID_TEST_POSTGRES_URL`, a role that may create
//! databases; each makes a database of its own and drops it.

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM_ENV: &str = "CORVID_TEST_PLANNING_URL";
const SCRATCH_ENV: &str = "CORVID_TEST_POSTGRES_SCRATCH_URL";

/// A database of the test's own, dropped when the test ends.
struct Database {
    admin: postgres::Client,
    name: String,
    url: String,
    /// Roles the test made, dropped after the database.
    roles: Vec<String>,
}

impl Database {
    fn new(tag: &str) -> Option<Database> {
        let Ok(base) = std::env::var("CORVID_TEST_POSTGRES_URL") else {
            eprintln!("skipping: set CORVID_TEST_POSTGRES_URL to plan in a schema of its own on PostgreSQL");
            return None;
        };
        let mut admin = postgres::Client::connect(&base, postgres::NoTls).expect("connect to the test database");
        let name = format!("corvid_plan_{tag}_{}", std::process::id());
        // Each on its own: neither may run inside a transaction.
        admin.batch_execute(&format!("DROP DATABASE IF EXISTS {name}")).unwrap();
        admin.batch_execute(&format!("CREATE DATABASE {name}")).unwrap();
        let (before, query) = base.split_once('?').map_or((base.as_str(), None), |(b, q)| (b, Some(q)));
        let root = before.rsplit_once('/').map_or(before, |(root, _)| root);
        let url = match query {
            Some(query) => format!("{root}/{name}?{query}"),
            None => format!("{root}/{name}"),
        };
        let database = Database { admin, name, url, roles: Vec::new() };
        // The weakest configuration: an extension in `public`, beside a
        // table the migrations never made, with a sequence of its own.
        database.client().batch_execute(
            "CREATE EXTENSION citext SCHEMA public;
             CREATE TABLE public.live_notes (id serial PRIMARY KEY, body text NOT NULL);
             INSERT INTO public.live_notes (body) VALUES ('kept'), ('also kept');",
        )
        .unwrap();
        Some(database)
    }

    /// A role that may connect and read, but may not create a schema in
    /// this database, and an address that acts as it. The address signs
    /// in as the test's own user and takes the role for the session, so
    /// the role needs no password.
    fn role_without_create(&mut self) -> (String, String) {
        let role = format!("{}_reader", self.name);
        self.admin.batch_execute(&format!("DROP ROLE IF EXISTS {role}")).unwrap();
        self.admin.batch_execute(&format!("CREATE ROLE {role} NOLOGIN")).unwrap();
        self.roles.push(role.clone());
        self.client().batch_execute(&format!("REVOKE CREATE ON DATABASE {} FROM PUBLIC, {role}", self.name)).unwrap();
        let separator = if self.url.contains('?') { '&' } else { '?' };
        (role.clone(), format!("{}{separator}options=-crole%3D{role}", self.url))
    }

    fn client(&self) -> postgres::Client {
        postgres::Client::connect(&self.url, postgres::NoTls).expect("connect to the test's database")
    }

    /// The schemas, every table's rows and every sequence's last value.
    fn state(&self) -> String {
        let mut client = self.client();
        let mut out = String::new();
        for row in client.query("SELECT nspname::text FROM pg_namespace ORDER BY 1", &[]).unwrap() {
            out += &format!("schema {}\n", row.get::<_, String>(0));
        }
        let tables: Vec<(String, String)> = client
            .query(
                "SELECT schemaname::text, tablename::text FROM pg_tables
                  WHERE schemaname NOT IN ('pg_catalog', 'information_schema') ORDER BY 1, 2",
                &[],
            )
            .unwrap()
            .iter()
            .map(|row| (row.get(0), row.get(1)))
            .collect();
        for (schema, table) in tables {
            let rows: Option<String> = client
                .query_one(&format!("SELECT string_agg(t::text, ' | ' ORDER BY t::text) FROM \"{schema}\".\"{table}\" t"), &[])
                .unwrap()
                .get(0);
            out += &format!("table {schema}.{table}: {}\n", rows.unwrap_or_default());
        }
        for row in client.query("SELECT schemaname::text, sequencename::text, last_value FROM pg_sequences ORDER BY 1, 2", &[]).unwrap() {
            out += &format!("sequence {}.{}: {:?}\n", row.get::<_, String>(0), row.get::<_, String>(1), row.get::<_, Option<i64>>(2));
        }
        out
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        let _ = self.admin.batch_execute(&format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.name));
        for role in &self.roles {
            let _ = self.admin.batch_execute(&format!("DROP ROLE IF EXISTS {role}"));
        }
    }
}

fn source(fields: &str) -> String {
    format!(
        "database library:\n    engine: postgres\n    location: env(\"{PROGRAM_ENV}\")\n    tls: disabled\n    connections: 2\n\ntable Shelf:\n    key shelf: Int\n{fields}\n\nagent main() -> String:\n    return \"x\"\n"
    )
}

fn corvid(args: &[&str], cwd: &Path, database: &Database) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(cwd).env(PROGRAM_ENV, &database.url).output().expect("run corvid")
}

#[track_caller]
fn ok(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "stdout={stdout}\nstderr={}", String::from_utf8_lossy(&out.stderr));
    stdout
}

#[track_caller]
fn refused(out: &Output) -> String {
    assert!(!out.status.success(), "the plan must be refused: {}", String::from_utf8_lossy(&out.stdout));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A project whose first migration is planned in its own schema and
/// applied, with a row in its table.
fn applied_project(database: &Database) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.cor"), source("    title: String")).unwrap();
    // The history names the installed extension, so the plan puts its
    // schema, `public`, on the path after the planning schema.
    std::fs::create_dir_all(root.join("migrations")).unwrap();
    std::fs::write(root.join("migrations/000_extension.sql"), "CREATE EXTENSION IF NOT EXISTS citext;\n").unwrap();
    let before = database.state();
    let first = ok(&corvid(&["migrate", "plan", "src/main.cor", "--in-its-own-schema"], root, database));
    assert!(first.contains("plan: wrote"), "{first}");
    assert_eq!(database.state(), before, "planning leaves the database as it was");
    ok(&corvid(&["migrate", "up", "--program", "src/main.cor", "--state", "target/state.json"], root, database));
    database.client().batch_execute("INSERT INTO \"Shelf\" VALUES (1, 'Dune', 1)").unwrap();
    // A record table in `public`, as another history might leave: a plan
    // in its own schema reads its own history's records, never this one.
    database
        .client()
        .batch_execute(
            "CREATE TABLE public.corvid_embedding_models (table_name text, column_name text, model_identity text, PRIMARY KEY (table_name, column_name));
             INSERT INTO public.corvid_embedding_models VALUES ('Shelf', 'meaning', 'someone else''s model');",
        )
        .unwrap();
    dir
}

/// A person with one database is no longer stuck at the second plan: it
/// is planned in a schema of its own, writes what a plan against an
/// empty scratch database writes, and leaves the database as it was.
#[test]
fn a_second_plan_runs_in_the_programs_own_database() {
    let Some(database) = Database::new("second") else { return };
    let dir = applied_project(&database);
    let root = dir.path();
    std::fs::write(root.join("src/main.cor"), source("    title: String\n    note: Option<String>")).unwrap();

    let before = database.state();
    let dry_run = ok(&corvid(&["migrate", "plan", "src/main.cor", "--in-its-own-schema", "--dry-run"], root, &database));
    assert!(dry_run.contains("ADD COLUMN \"note\""), "{dry_run}");
    if std::env::var(SCRATCH_ENV).is_ok() {
        let scratch = ok(&corvid(&["migrate", "plan", "src/main.cor", "--scratch", SCRATCH_ENV, "--dry-run"], root, &database));
        assert_eq!(dry_run, scratch, "a plan in its own schema writes what a plan against an empty database writes");
    }
    let second = ok(&corvid(&["migrate", "plan", "src/main.cor", "--in-its-own-schema"], root, &database));
    assert!(second.contains("plan: wrote"), "{second}");
    assert_eq!(database.state(), before, "the plan leaves the schemas, rows and sequences as they were");

    let named = "corvid_planning";
    database.client().batch_execute(&format!("CREATE SCHEMA {named}")).unwrap();
    let before = database.state();
    let again = ok(&corvid(&["migrate", "plan", "src/main.cor", "--in-schema", named], root, &database));
    assert!(again.contains("already match"), "{again}");
    assert_eq!(database.state(), before, "the named schema is left empty");

    database.client().batch_execute(&format!("CREATE TABLE {named}.kept (a int)")).unwrap();
    let stderr = refused(&corvid(&["migrate", "plan", "src/main.cor", "--in-schema", named], root, &database));
    assert!(stderr.contains("is not empty"), "{stderr}");

    let stderr = refused(&corvid(&["migrate", "plan", "src/main.cor", "--in-schema", "no_such_schema"], root, &database));
    assert!(stderr.contains("there is no schema `no_such_schema`"), "{stderr}");
}

/// Every way a migration could reach outside the planning schema is
/// refused, and none leaves a trace beyond the one a refusal names.
#[test]
fn a_migration_that_reaches_outside_its_schema_is_refused() {
    let Some(database) = Database::new("refused") else { return };
    let dir = applied_project(&database);
    let root = dir.path();
    let bad = root.join("migrations/002_reaches_out.sql");
    let attempt = |sql: &str| {
        std::fs::write(&bad, sql).unwrap();
        let out = corvid(&["migrate", "plan", "src/main.cor", "--in-its-own-schema"], root, &database);
        std::fs::remove_file(&bad).unwrap();
        refused(&out)
    };
    let cases: &[(&str, &str)] = &[
        // Named in the text: refused before anything runs.
        ("DELETE FROM public.live_notes;", "names schema `public`"),
        ("CREATE EXTENSION IF NOT EXISTS hstore;", "creates extension `hstore`, which this database does not have"),
        ("DROP EXTENSION citext;", "runs `DROP EXTENSION citext`"),
        ("SELECT dblink_exec('dbname=x', 'DROP TABLE live_notes');", "uses `dblink_exec`"),
        ("COPY \"Shelf\" TO PROGRAM 'cat';", "uses `to program`"),
        ("CREATE TABLE t (a int);\nCOMMIT;", "the migration contains `COMMIT`"),
        // A sequence's number set by `setval` is not rolled back, and can
        // go backwards, so the application's next row would take an id a
        // row already has. The name is in a string, out of the schema
        // check's sight, so the word itself is refused.
        ("SELECT setval('public.live_notes_id_seq', 1, false);", "uses `setval`"),
        ("DO $$ BEGIN PERFORM setval('live_notes_id_seq', 1); END $$;", "uses `setval`"),
        ("SELECT pg_catalog.setval('live_notes_id_seq', 1);", "uses `setval`"),
        // Seen only by the locks, after the statement.
        ("DO $$ BEGIN EXECUTE 'DELETE FROM public.live_notes'; END $$;", "writes to table `public.live_notes`"),
        ("CREATE TABLE kept (a int);\nDROP TABLE IF EXISTS live_notes;", "writes to table `public.live_notes`"),
        ("UPDATE live_notes SET body = 'changed';", "writes to table `public.live_notes`"),
        // A migration may not change what keeps the plan in its schema.
        ("SET search_path = public;\nCREATE TABLE x (a int);", "changes search_path"),
        ("SET LOCAL lock_timeout = 0;", "changes lock_timeout"),
        ("SET statement_timeout = 0;", "changes statement_timeout"),
    ];
    for (sql, expected) in cases {
        let before = database.state();
        let stderr = attempt(sql);
        assert!(stderr.contains(expected), "`{sql}` should be refused with {expected:?}: {stderr}");
        assert_eq!(database.state(), before, "`{sql}` left the database as it was");
    }

    // A sequence's number is not rolled back: the refusal says so, and
    // it is the one thing that changes.
    let before = database.state();
    let stderr = attempt("SELECT nextval('live_notes_id_seq');");
    assert!(stderr.contains("writes to sequence `public.live_notes_id_seq`") && stderr.contains("next number skips"), "{stderr}");
    let after = database.state();
    let without_sequence = |state: &str| state.lines().filter(|l| !l.starts_with("sequence public.live_notes_id_seq")).collect::<Vec<_>>().join("\n");
    assert_eq!(without_sequence(&after), without_sequence(&before), "only the sequence moved");
    assert_ne!(after, before, "the sequence moved, as the refusal says");
}

/// Without `--in-its-own-schema`, a database that holds data is still
/// refused as a scratch database, and the refusal names the way forward.
#[test]
fn a_scratch_database_that_holds_data_names_the_new_flag() {
    let Some(database) = Database::new("scratch") else { return };
    let dir = applied_project(&database);
    let out = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["migrate", "plan", "src/main.cor", "--scratch", PROGRAM_ENV])
        .current_dir(dir.path())
        .env(PROGRAM_ENV, &database.url)
        .output()
        .expect("run corvid");
    let stderr = refused(&out);
    assert!(stderr.contains("is not empty") && stderr.contains("--in-its-own-schema"), "{stderr}");
}

/// A person whose role may not create a schema is told to make one and
/// name it; with an empty schema the role owns, the plan runs there and
/// leaves it empty.
#[test]
fn a_role_that_may_not_create_a_schema_plans_in_one_it_was_given() {
    let Some(mut database) = Database::new("role") else { return };
    let dir = applied_project(&database);
    let root = dir.path();
    std::fs::write(root.join("src/main.cor"), source("    title: String\n    note: Option<String>")).unwrap();
    let (role, url) = database.role_without_create();
    let as_role = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(root).env(PROGRAM_ENV, &url).output().expect("run corvid")
    };

    let before = database.state();
    let stderr = refused(&as_role(&["migrate", "plan", "src/main.cor", "--in-its-own-schema"]));
    assert!(stderr.contains("cannot create the planning schema") && stderr.contains("--in-schema NAME"), "{stderr}");
    assert_eq!(database.state(), before, "the refused plan left the database as it was");

    database.client().batch_execute(&format!("CREATE SCHEMA planning AUTHORIZATION {role}")).unwrap();
    let before = database.state();
    let planned = ok(&as_role(&["migrate", "plan", "src/main.cor", "--in-schema", "planning"]));
    assert!(planned.contains("plan: wrote"), "{planned}");
    assert_eq!(database.state(), before, "the given schema is left empty and nothing else moved");
}
