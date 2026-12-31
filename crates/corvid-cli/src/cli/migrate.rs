//! `corvid migrate` clap argument tree — slice 27 / migrations
//! surface, decomposed in Phase 20j-A1.
//!
//! Owns the [`MigrateCommand`] subcommand enum that the
//! `corvid migrate plan|status|up|down|rekey` dispatch arms in main.rs
//! consume.

use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum MigrateCommand {
    /// Write the migration that brings the stored tables to the program's declarations.
    Plan {
        /// The Corvid source whose `table` declarations to plan. Inside a
        /// project it may be left out: the project's `src/main.cor`.
        source: Option<PathBuf>,
        /// Directory containing ordered `.sql` migration files.
        #[arg(long, value_name = "DIR", default_value = "migrations")]
        dir: PathBuf,
        /// Print the planned migration without writing it.
        #[arg(long)]
        dry_run: bool,
        /// For a Postgres program: the environment variable holding a
        /// scratch database's connection string. The planner applies the
        /// migrations there inside a transaction it rolls back, and refuses
        /// a database that is not empty.
        #[arg(long, value_name = "ENV_VAR")]
        scratch: Option<String>,
        /// For a Postgres program with one database: plan in the program's
        /// own database, inside a schema the plan creates and removes. It
        /// all runs in a transaction that is rolled back, and a migration
        /// that would reach outside that schema is refused.
        #[arg(long, conflicts_with_all = ["scratch", "in_schema"])]
        in_its_own_schema: bool,
        /// As `--in-its-own-schema`, in an empty schema you made, for a
        /// role that may not create one.
        #[arg(long, value_name = "NAME", conflicts_with = "scratch")]
        in_schema: Option<String>,
    },
    /// Report applied, pending, and drifted migrations.
    Status {
        /// Directory containing ordered `.sql` migration files.
        #[arg(long, value_name = "DIR", default_value = "migrations")]
        dir: PathBuf,
        /// State file used to record applied migration checksums.
        #[arg(
            long,
            value_name = "PATH",
            default_value = "target/corvid-migrations.json"
        )]
        state: PathBuf,
        /// SQLite database file migrations are checked against.
        ///
        /// With neither this nor `--program`: inside a project whose
        /// program declares a `database`, that database, as `--program`
        /// would name it; otherwise `target/corvid.sqlite`.
        #[arg(long, value_name = "PATH")]
        database: Option<PathBuf>,
        /// Show what would be checked without writing state.
        #[arg(long)]
        dry_run: bool,
        /// Also print every migration with its checksum and the state
        /// fields, for a script that reads them or for looking into a problem.
        #[arg(long)]
        details: bool,
        /// The Corvid program whose `database` block names the database,
        /// engine, connection string and TLS policy, instead of `--database`.
        #[arg(long, value_name = "SOURCE", conflicts_with = "database")]
        program: Option<PathBuf>,
    },
    /// Apply pending migrations in order.
    Up {
        /// Directory containing ordered `.sql` migration files.
        #[arg(long, value_name = "DIR", default_value = "migrations")]
        dir: PathBuf,
        /// State file used to record applied migration checksums.
        #[arg(
            long,
            value_name = "PATH",
            default_value = "target/corvid-migrations.json"
        )]
        state: PathBuf,
        /// SQLite database file migrations are executed against.
        ///
        /// With neither this nor `--program`: inside a project whose
        /// program declares a `database`, that database, as `--program`
        /// would name it; otherwise `target/corvid.sqlite`.
        #[arg(long, value_name = "PATH")]
        database: Option<PathBuf>,
        /// Report pending migrations without applying them.
        #[arg(long)]
        dry_run: bool,
        /// Also print every migration with its checksum and the state
        /// fields, for a script that reads them or for looking into a problem.
        #[arg(long)]
        details: bool,
        /// The Corvid program whose `database` block names the database,
        /// engine, connection string and TLS policy, instead of `--database`.
        #[arg(long, value_name = "SOURCE", conflicts_with = "database")]
        program: Option<PathBuf>,
    },
    /// Roll back the latest migration when a down migration exists.
    Down {
        /// Directory containing ordered `.sql` migration files.
        #[arg(long, value_name = "DIR", default_value = "migrations")]
        dir: PathBuf,
        /// Directory containing reviewed rollback SQL files named `<migration>.down.sql`.
        #[arg(long, value_name = "DIR", default_value = "migrations/down")]
        down_dir: PathBuf,
        /// State file used to record applied migration checksums.
        #[arg(
            long,
            value_name = "PATH",
            default_value = "target/corvid-migrations.json"
        )]
        state: PathBuf,
        /// SQLite database file associated with migration state.
        ///
        /// With neither this nor `--program`: inside a project whose
        /// program declares a `database`, that database, as `--program`
        /// would name it; otherwise `target/corvid.sqlite`.
        #[arg(long, value_name = "PATH")]
        database: Option<PathBuf>,
        /// Report the rollback candidate without mutating state.
        #[arg(long)]
        dry_run: bool,
        /// Also print the history and the state fields after the sentence,
        /// for a script that reads them or for looking into a problem.
        #[arg(long)]
        details: bool,
        /// The Corvid program whose `database` block names the database,
        /// engine, connection string and TLS policy, instead of `--database`.
        #[arg(long, value_name = "SOURCE", conflicts_with = "database")]
        program: Option<PathBuf>,
    },
    /// Seal every row still under a database's `previous:` key again under
    /// its current key, so the previous key can be retired.
    Rekey {
        /// The Corvid program whose `database` blocks name the keys.
        program: PathBuf,
        /// Count the rows still under the previous key without changing any.
        #[arg(long)]
        dry_run: bool,
        /// Rows read and saved again at a time.
        #[arg(long, value_name = "ROWS", default_value_t = 500)]
        batch: u32,
    },
}
