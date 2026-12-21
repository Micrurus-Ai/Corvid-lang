//! Each engine's SQL for the same table operation (B09 P4).
//!
//! An operation means the same thing on every engine; only its spelling
//! differs. Parameters are `?1` on SQLite and `$1` on Postgres, where
//! each also carries the column's type so Postgres never has to guess
//! it. Equality that matches missing values is `IS` on SQLite and
//! `IS NOT DISTINCT FROM` on Postgres. JSON-stored columns are `JSONB` on
//! Postgres and are read back as text, so both engines hand the
//! interpreter the same values.

use super::{quote, ColumnKind, TableRef};
use crate::db::DbValue;
use crate::errors::RuntimeError;

/// The engine a table's database runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TableEngine {
    Sqlite,
    /// `tls` is whether the connection must be encrypted, as the
    /// `database` block's `tls:` setting declares, and `connections` how
    /// many connections its pool holds at most.
    Postgres { tls: bool, connections: u32 },
}

impl TableEngine {
    /// The engine a `database` block names, with its `tls:` and
    /// `connections:` settings. The checker requires both for Postgres,
    /// so a Postgres block without a pool size names no engine.
    pub fn from_declaration(engine: &str, tls: Option<&str>, connections: Option<u32>) -> Option<Self> {
        match engine {
            "sqlite" => Some(Self::Sqlite),
            "postgres" => Some(Self::Postgres { tls: tls != Some("disabled"), connections: connections? }),
            _ => None,
        }
    }

    /// The trace names the engine in each table call's arguments, so a
    /// replay is checked against the engine that recorded it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres { .. } => "postgres",
        }
    }

    pub fn is_postgres(self) -> bool {
        matches!(self, Self::Postgres { .. })
    }

    /// The `n`th parameter, bound to a column of `kind`. A `Float`
    /// compared with an `Int` column stays a float, so both engines
    /// compare the two as numbers.
    pub fn mark(self, n: usize, kind: ColumnKind, value: &DbValue) -> String {
        match self {
            Self::Sqlite => format!("?{n}"),
            // JSON, money and time travel as text and are cast in SQL to
            // the column's type, because the client's binary encodings of
            // `jsonb`, `numeric` and the domains are not text.
            Self::Postgres { .. } if kind == ColumnKind::Json || kind.is_exact_text() || kind == ColumnKind::Sealed => {
                format!("(${n}::text)::{}", postgres_type(kind))
            }
            // An embedding travels as pgvector's text form (see `bind`) and
            // is cast to the column's `vector(N)`.
            Self::Postgres { .. } if matches!(kind, ColumnKind::Embedding { .. }) => {
                format!("(${n}::text)::{}", postgres_type(kind))
            }
            Self::Postgres { .. } => {
                let kind = match (kind, value) {
                    (ColumnKind::Integer, DbValue::Float(_)) => ColumnKind::Real,
                    (kind, _) => kind,
                };
                format!("${n}::{}", postgres_type(kind))
            }
        }
    }

    /// The `n`th parameter when it is a row count, as `LIMIT` takes.
    pub fn count_mark(self, n: usize) -> String {
        self.mark(n, ColumnKind::Integer, &DbValue::Integer(0))
    }

    /// `left` equals `right`, where either may be missing.
    pub fn same(self, left: &str, right: &str) -> String {
        let op = if self.is_postgres() { "IS NOT DISTINCT FROM" } else { "IS" };
        format!("{left} {op} {right}")
    }

    /// `left` differs from `right`, where either may be missing.
    pub fn different(self, left: &str, right: &str) -> String {
        let op = if self.is_postgres() { "IS DISTINCT FROM" } else { "IS NOT" };
        format!("{left} {op} {right}")
    }

    pub fn literal_bool(self, value: bool) -> &'static str {
        match (self.is_postgres(), value) {
            (true, true) => "TRUE",
            (true, false) => "FALSE",
            (false, true) => "1",
            (false, false) => "0",
        }
    }

    /// A `Bool` column read as a condition.
    pub fn bool_column(self, column: &str) -> String {
        if self.is_postgres() { column.to_string() } else { format!("{column} <> 0") }
    }

    pub fn contains(self, column: &str, needle: &str) -> String {
        if self.is_postgres() {
            format!("strpos({column}, {needle}) > 0")
        } else {
            format!("instr({column}, {needle}) > 0")
        }
    }

    pub fn starts_with(self, column: &str, prefix: &str) -> String {
        if self.is_postgres() {
            format!("left({column}, length({prefix})) = {prefix}")
        } else {
            format!("substr({column}, 1, length({prefix})) = {prefix}")
        }
    }

    pub fn ends_with(self, column: &str, suffix: &str) -> String {
        if self.is_postgres() {
            format!("right({column}, length({suffix})) = {suffix}")
        } else {
            format!("(length({suffix}) = 0 OR substr({column}, -length({suffix})) = {suffix})")
        }
    }

    /// The column list a `SELECT` reads, in [`TableRef::columns`]
    /// order. Postgres reads `JSONB` and the money and time domains as
    /// text, which is how the interpreter reads them on every engine.
    pub fn select_list(self, table: &TableRef<'_>) -> String {
        table
            .columns
            .iter()
            .zip(table.kinds)
            .map(|(column, kind)| match (self.is_postgres(), kind) {
                (true, kind) if *kind == ColumnKind::Json || kind.is_exact_text() || *kind == ColumnKind::Sealed => {
                    format!("{}::text AS {}", quote(column), quote(column))
                }
                (true, ColumnKind::Embedding { .. }) => format!("{}::text AS {}", quote(column), quote(column)),
                _ => quote(column),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The SQL type a column of `kind` declares on this engine, with the
    /// collation it compares by where SQLite's text order is not the
    /// value's order.
    pub fn column_type(self, kind: ColumnKind) -> String {
        match (self, kind.sqlite_collation()) {
            (Self::Sqlite, Some(collation)) => format!("{} COLLATE {collation}", kind.sql_type()),
            (Self::Sqlite, None) => kind.sql_type().to_string(),
            (Self::Postgres { .. }, _) => postgres_type(kind).to_string(),
        }
    }

    /// The kind a stored column's type names on this engine, if Corvid
    /// created it: the inverse of [`Self::column_type`].
    pub fn kind_of(self, sql_type: &str) -> Option<ColumnKind> {
        match self {
            Self::Sqlite => ColumnKind::from_sql_type(sql_type).or_else(|| sqlite_affinity_kind(sql_type)),
            Self::Postgres { .. } => {
                let sql_type = sql_type.trim();
                ColumnKind::ALL.into_iter().find(|kind| postgres_type(*kind).eq_ignore_ascii_case(sql_type)).or_else(|| {
                    // `vector(3)`, with only the digits Corvid writes, so
                    // `vector(03)` is not read as 3.
                    let lower = sql_type.to_ascii_lowercase();
                    let dimension = lower.strip_prefix("vector(")?.strip_suffix(')')?;
                    let kind = ColumnKind::Embedding { dimension: dimension.parse().ok()? };
                    (postgres_type(kind) == lower).then_some(kind)
                })
            }
        }
    }

    /// The statement a column of `kind` needs before it is declared on
    /// Postgres: the domain it is declared with (B09 P8b), or for an
    /// embedding the pgvector extension (embeddings E3b), so a database
    /// without pgvector is told by name when the migration runs. `None` on
    /// SQLite and for kinds Postgres stores in one of its own types. It does
    /// nothing when what it creates already exists, so every table and
    /// migration that needs one can begin with it.
    pub fn domain_definition(self, kind: ColumnKind) -> Option<String> {
        if !self.is_postgres() {
            return None;
        }
        if matches!(kind, ColumnKind::Embedding { .. }) {
            return Some("CREATE EXTENSION IF NOT EXISTS vector;".to_string());
        }
        let base = postgres_domain_base(kind)?;
        Some(format!(
            "DO $$ BEGIN CREATE DOMAIN {} AS {base}; EXCEPTION WHEN duplicate_object THEN NULL; END $$;",
            postgres_type(kind)
        ))
    }

    /// A value as it is bound to a column of `kind` (embeddings E3b): on
    /// Postgres an embedding's stored form becomes pgvector's text form,
    /// `[0.5,-0.25,1]`, its model being the column's (recorded in its
    /// comment), not each value's.
    pub fn bind(self, kind: ColumnKind, value: DbValue) -> Result<DbValue, RuntimeError> {
        match (self, kind, value) {
            (Self::Postgres { .. }, ColumnKind::Embedding { .. }, DbValue::Bytes(bytes)) => {
                Ok(DbValue::Text(crate::embedding_column::vector_text(&crate::embedding_column::numbers(&bytes).map_err(RuntimeError::Other)?)))
            }
            (_, _, value) => Ok(value),
        }
    }

    /// Whether a column's type or nullability changes by rebuilding the
    /// table (SQLite, which cannot alter a column) or in place.
    pub fn rebuilds_to_alter(self) -> bool {
        !self.is_postgres()
    }
}

fn postgres_type(kind: ColumnKind) -> std::borrow::Cow<'static, str> {
    std::borrow::Cow::Borrowed(match kind {
        ColumnKind::Integer => "bigint",
        ColumnKind::Real => "double precision",
        ColumnKind::Text => "text",
        ColumnKind::Boolean => "boolean",
        ColumnKind::Json => "jsonb",
        ColumnKind::Bytes => "bytea",
        // B09 P8b — a domain each, so the stored schema says which Corvid
        // type a column holds; see `postgres_domain_base`.
        ColumnKind::Decimal => "corvid_decimal",
        ColumnKind::Duration => "corvid_duration",
        ColumnKind::Instant => "corvid_instant",
        ColumnKind::ZonedTime => "corvid_zoned_time",
        ColumnKind::TimeZone => "corvid_time_zone",
        ColumnKind::Currency => "corvid_currency",
        ColumnKind::Locale => "corvid_locale",
        // Encryption at rest (K2): sealed text, so the schema says the
        // column holds a secret and a value that is not sealed is refused.
        ColumnKind::Sealed => "corvid_sealed",
        // Embeddings E3b: pgvector's `vector(N)`, its model recorded in the
        // migration history's `corvid_embedding_models` (embedding models
        // MI-2); older histories recorded it in the column's comment.
        ColumnKind::Embedding { dimension } => return std::borrow::Cow::Owned(format!("vector({dimension})")),
    })
}

/// What each money and time domain is on Postgres. A decimal is
/// `numeric`, exact at any scale and compared by value; a duration is its
/// count of nanoseconds, which needs 39 digits. The text forms compare in
/// byte order (`COLLATE "C"`), so a locale's rules never reorder an
/// instant's fixed-width text, and an instant must have that form.
fn postgres_domain_base(kind: ColumnKind) -> Option<std::borrow::Cow<'static, str>> {
    Some(std::borrow::Cow::Borrowed(match kind {
        ColumnKind::Decimal => "numeric",
        ColumnKind::Duration => "numeric(39, 0)",
        ColumnKind::Instant => {
            r#"text COLLATE "C" CHECK (VALUE ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{9}Z$')"#
        }
        ColumnKind::ZonedTime | ColumnKind::TimeZone | ColumnKind::Currency | ColumnKind::Locale => r#"text COLLATE "C""#,
        ColumnKind::Sealed => r#"text CHECK (VALUE LIKE 'corvid:v1:%')"#,
        _ => return None,
    }))
}

#[cfg(test)]
mod embedding_column_tests {
    use super::{ColumnKind, TableEngine};
    use crate::db::DbValue;

    /// An embedding column is pgvector's `vector(N)` on Postgres (embeddings
    /// E3b), read back from its type for the migration planner; the
    /// migration begins with the extension; a value is bound as pgvector's
    /// text form; the model is recorded in the column's comment.
    #[test]
    fn a_postgres_embedding_column_is_a_pgvector_vector() {
        let postgres = TableEngine::Postgres { tls: false, connections: 1 };
        let kind = ColumnKind::Embedding { dimension: 3 };
        assert_eq!(postgres.column_type(kind), "vector(3)");
        assert_eq!(postgres.kind_of("vector(3)"), Some(kind));
        for name in ["vector(03)", "vector()", "vector", "corvid_embedding_3"] {
            assert_eq!(postgres.kind_of(name), None, "{name}");
        }
        assert_eq!(postgres.domain_definition(kind).as_deref(), Some("CREATE EXTENSION IF NOT EXISTS vector;"));
        assert_eq!(TableEngine::Sqlite.domain_definition(kind), None);

        let identity = crate::embedding_column::model_identity("openai", "text-embedding-3-small");
        let stored = crate::embedding_column::encode(&identity, &[0.5, -0.25, 1.0]).unwrap();
        assert_eq!(postgres.bind(kind, DbValue::Bytes(stored.clone())).unwrap(), DbValue::Text("[0.5,-0.25,1]".into()));
        assert_eq!(TableEngine::Sqlite.bind(kind, DbValue::Bytes(stored.clone())).unwrap(), DbValue::Bytes(stored));
        assert!(postgres.mark(1, kind, &DbValue::Text(String::new())).contains("::vector(3)"));
    }

    /// pgvector's text form reads back exactly, held to the dimension.
    #[test]
    fn a_vector_in_text_form_reads_back_exactly() {
        let values = [0.1f32, -2.5e-8, 1.0];
        let text = crate::embedding_column::vector_text(&values);
        assert_eq!(crate::embedding_column::parse_vector_text(&text, "m", 3).unwrap(), values);
        assert!(crate::embedding_column::parse_vector_text(&text, "m", 4).unwrap_err().contains("`embeds: 4`"));
        assert!(crate::embedding_column::parse_vector_text("nope", "m", 3).is_err());
    }
}

/// The kind a hand-written SQLite column holds by SQLite's own affinity
/// rules, for the three kinds whose storage is plain: a type naming `INT`
/// stores integers, one naming `CHAR`, `CLOB` or `TEXT` stores text, and
/// one naming `REAL`, `FLOA` or `DOUB` stores reals, in that order of
/// precedence, as SQLite decides it. So `BIGINT`, `VARCHAR(80)` and
/// `DOUBLE` read as Corvid's `INTEGER`, `TEXT` and `REAL`. Asked only after
/// the exact names Corvid writes, so `JSON TEXT` is still JSON; any other
/// type (`NUMERIC`, `DATETIME`, `BOOL`) is not read, and the planner says so.
fn sqlite_affinity_kind(sql_type: &str) -> Option<ColumnKind> {
    let upper = sql_type.to_ascii_uppercase();
    if upper.contains("INT") {
        Some(ColumnKind::Integer)
    } else if ["CHAR", "CLOB", "TEXT"].iter().any(|name| upper.contains(name)) {
        Some(ColumnKind::Text)
    } else if upper.contains("BLOB") {
        None
    } else if ["REAL", "FLOA", "DOUB"].iter().any(|name| upper.contains(name)) {
        Some(ColumnKind::Real)
    } else {
        None
    }
}

#[cfg(test)]
mod sqlite_affinity_tests {
    use super::*;

    #[test]
    fn a_hand_written_type_reads_by_sqlites_affinity() {
        for (written, kind) in [
            ("INT", Some(ColumnKind::Integer)),
            ("bigint", Some(ColumnKind::Integer)),
            ("TINYINT", Some(ColumnKind::Integer)),
            ("VARCHAR(80)", Some(ColumnKind::Text)),
            ("character varying", Some(ColumnKind::Text)),
            ("CLOB", Some(ColumnKind::Text)),
            ("DOUBLE PRECISION", Some(ColumnKind::Real)),
            ("FLOAT", Some(ColumnKind::Real)),
            ("NUMERIC", None),
            ("DATETIME", None),
            ("BOOL", None),
            ("BLOB", Some(ColumnKind::Bytes)),
        ] {
            assert_eq!(TableEngine::Sqlite.kind_of(written), kind, "{written}");
        }
        // Corvid's own names keep their kinds.
        assert_eq!(TableEngine::Sqlite.kind_of("JSON TEXT"), Some(ColumnKind::Json));
        assert_eq!(TableEngine::Sqlite.kind_of("DECIMAL TEXT"), Some(ColumnKind::Decimal));
        assert_eq!(TableEngine::Sqlite.kind_of("BOOLEAN"), Some(ColumnKind::Boolean));
    }
}
