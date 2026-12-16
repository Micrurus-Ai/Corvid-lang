//! How a table field is stored (B09): the column kind each field type
//! maps to and the SQL type each kind declares on SQLite. The checker
//! decides which columns a query may compare from this, and the runtime
//! and the migration planner store and plan columns from it, so the
//! three never disagree.

use crate::Type;

/// How a field's values are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ColumnKind {
    Integer,
    Real,
    Text,
    /// A `Bool`, stored as 0 or 1.
    Boolean,
    /// Any other type, stored as its public JSON text.
    Json,
    /// B09 P8a — a `Decimal`, as its exact text (`19.90`), compared by
    /// value through the `corvid_decimal` collation.
    Decimal,
    /// A `Duration`, as its count of nanoseconds (`5400000000000` for an
    /// hour and a half), compared by value: through the `corvid_duration`
    /// collation on SQLite, whose integers cannot hold Corvid's 128-bit
    /// nanoseconds, and as `numeric` on Postgres.
    Duration,
    /// An `Instant`, as UTC RFC 3339 text with all nine fractional
    /// digits, which sorts in time order.
    Instant,
    /// A `ZonedTime`, as its instant's sortable text and its zone,
    /// `2026-03-29T01:30:00.000000000Z[Europe/Berlin]`.
    ZonedTime,
    /// A `TimeZone`, as its IANA name.
    TimeZone,
    /// A `Currency`, as its ISO 4217 code.
    Currency,
    /// A `Locale`, as its canonical BCP 47 tag.
    Locale,
    /// B09 P8c — `Bytes`, as the bytes themselves: `BLOB` on SQLite,
    /// `bytea` on Postgres. Compared bytewise, with no order.
    Bytes,
    /// Encryption at rest (K2): a `Secret` in a database with a data key,
    /// as `corvid:v1:<key id>:<base64url>` sealed to its table, column and
    /// row. The database holds only ciphertext under a fresh nonce, so the
    /// column is neither compared nor ordered.
    Sealed,
    /// Embeddings E2b: an `Embedding<m>`, as a `BLOB` holding the identity
    /// of the model that made it and then its numbers as little-endian
    /// 32-bit floats (see `corvid_runtime::embedding_column`). The declared
    /// type carries the dimension, `EMBEDDING BLOB(1536)`, so a change of
    /// dimension is a type change the migration planner refuses. A
    /// vector is searched by closeness with `nearest`, never compared or
    /// ordered.
    Embedding { dimension: u32 },
}

impl ColumnKind {
    /// The declared SQL type. Each kind has its own, so the stored
    /// schema records how a column is stored and the migration planner
    /// can see a change from `Int` to `Bool`, from `String` to a
    /// JSON-stored type, or from `String` to `Decimal`, rather than
    /// reading stored values as another type. `BOOLEAN` has SQLite's
    /// numeric affinity, which keeps 0 and 1 as integers. Every name
    /// ending in `TEXT` has text affinity (none contains `INT`), so text
    /// such as `5` is never turned into a number.
    pub fn sql_type(self) -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed(match self {
            Self::Integer => "INTEGER",
            Self::Real => "REAL",
            Self::Text => "TEXT",
            Self::Boolean => "BOOLEAN",
            Self::Json => "JSON TEXT",
            Self::Decimal => "DECIMAL TEXT",
            Self::Duration => "DURATION TEXT",
            Self::Instant => "INSTANT TEXT",
            Self::ZonedTime => "ZONED TIME TEXT",
            Self::TimeZone => "TIME ZONE TEXT",
            Self::Currency => "CURRENCY TEXT",
            Self::Locale => "LOCALE TEXT",
            Self::Bytes => "BLOB",
            Self::Sealed => "SEALED TEXT",
            Self::Embedding { dimension } => return std::borrow::Cow::Owned(format!("EMBEDDING BLOB({dimension})")),
        })
    }

    /// Every kind without a parameter, for reading a stored column's
    /// declared type back; [`Self::from_sql_type`] reads an embedding's
    /// dimension from its type.
    pub const ALL: [ColumnKind; 14] = [
        Self::Integer,
        Self::Real,
        Self::Text,
        Self::Boolean,
        Self::Json,
        Self::Decimal,
        Self::Duration,
        Self::Instant,
        Self::ZonedTime,
        Self::TimeZone,
        Self::Currency,
        Self::Locale,
        Self::Bytes,
        Self::Sealed,
    ];

    /// The kind a stored column's declared type names, if Corvid
    /// created it.
    pub fn from_sql_type(sql_type: &str) -> Option<Self> {
        let sql_type = sql_type.trim();
        if let Some(kind) = Self::ALL.into_iter().find(|kind| kind.sql_type().eq_ignore_ascii_case(sql_type)) {
            return Some(kind);
        }
        let upper = sql_type.to_ascii_uppercase();
        let dimension = upper.strip_prefix("EMBEDDING BLOB(")?.strip_suffix(')')?;
        // Only the digits Corvid writes, so `EMBEDDING(+3)` is not read as 3.
        if dimension.is_empty() || !dimension.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let kind = Self::Embedding { dimension: dimension.parse().ok()? };
        (kind.sql_type() == upper).then_some(kind)
    }

    /// The SQLite collation a column of this kind compares with, where
    /// text order is not value order. Corvid registers each on every
    /// SQLite connection it opens.
    pub fn sqlite_collation(self) -> Option<&'static str> {
        match self {
            Self::Decimal => Some(DECIMAL_COLLATION),
            Self::Duration => Some(DURATION_COLLATION),
            _ => None,
        }
    }

    /// Whether the kind stores one of the money and time types in a
    /// column that compares it exactly (B09 P8a).
    pub fn is_exact_text(self) -> bool {
        matches!(
            self,
            Self::Decimal | Self::Duration | Self::Instant | Self::ZonedTime | Self::TimeZone | Self::Currency | Self::Locale
        )
    }

    /// Whether the type stored has an order in Corvid, so `order_by` may
    /// sort by it. A zoned time compares only by equality, since two in
    /// different zones can be the same instant, and `Bytes` only by
    /// equality, as in Corvid.
    pub fn is_ordered(self) -> bool {
        !matches!(
            self,
            Self::ZonedTime | Self::TimeZone | Self::Currency | Self::Locale | Self::Bytes | Self::Json | Self::Sealed | Self::Embedding { .. }
        )
    }

    /// Why the database cannot compare values of this kind, or `None`
    /// when it can. JSON text compares as text, not as the value, and a
    /// sealed `Secret` is ciphertext under a fresh nonce, so two equal
    /// secrets never store the same text. A `where`, a `unique` rule and
    /// a grouping all read this one rule.
    pub fn not_comparable(self) -> Option<&'static str> {
        match self {
            Self::Json => Some("is stored as JSON"),
            Self::Sealed => Some("is a `Secret`, stored sealed as ciphertext"),
            Self::Embedding { .. } => Some("is an embedding, which is searched by closeness with `nearest`, not compared"),
            _ => None,
        }
    }

    /// The Corvid type a column of this kind holds, for messages.
    pub fn type_name(self) -> &'static str {
        match self {
            Self::Integer => "Int",
            Self::Real => "Float",
            Self::Text => "String",
            Self::Boolean => "Bool",
            Self::Json => "a JSON-stored type",
            Self::Decimal => "Decimal",
            Self::Duration => "Duration",
            Self::Instant => "Instant",
            Self::ZonedTime => "ZonedTime",
            Self::TimeZone => "TimeZone",
            Self::Currency => "Currency",
            Self::Locale => "Locale",
            Self::Bytes => "Bytes",
            Self::Sealed => "Secret",
            Self::Embedding { .. } => "Embedding",
        }
    }
}

/// The SQLite collation that compares decimal text by value.
pub const DECIMAL_COLLATION: &str = "corvid_decimal";
/// The SQLite collation that compares a duration's nanosecond count by value.
pub const DURATION_COLLATION: &str = "corvid_duration";

/// How a field of type `ty` is stored, and whether the column admits
/// `NULL`. The interpreter and the migration planner both decide
/// columns here. `Option<T>` is a nullable column of `T`'s kind, except
/// when `T` is itself an `Option`: `Some(None)` and `None` would both be
/// `NULL`, so a nested option is stored as JSON.
pub fn column_kind(ty: &Type) -> (ColumnKind, bool) {
    match ty {
        Type::Tainted(inner) | Type::Uncertain(inner) => column_kind(inner),
        Type::Option(inner) => match untainted(inner) {
            Type::Option(_) => (ColumnKind::Json, true),
            inner => (column_kind(inner).0, true),
        },
        Type::Int => (ColumnKind::Integer, false),
        Type::Float => (ColumnKind::Real, false),
        Type::String => (ColumnKind::Text, false),
        Type::Bool => (ColumnKind::Boolean, false),
        Type::Decimal => (ColumnKind::Decimal, false),
        Type::Duration => (ColumnKind::Duration, false),
        Type::Instant => (ColumnKind::Instant, false),
        Type::ZonedTime => (ColumnKind::ZonedTime, false),
        Type::TimeZone => (ColumnKind::TimeZone, false),
        Type::Currency => (ColumnKind::Currency, false),
        Type::Locale => (ColumnKind::Locale, false),
        Type::Bytes => (ColumnKind::Bytes, false),
        // A `Secret` is stored sealed (K2); the checker allows the column
        // only in a database that declares a data key.
        Type::Secret => (ColumnKind::Sealed, false),
        // An embedding is stored as its vector (E2b); the checker allows
        // it only as a column of its own, on SQLite.
        Type::Embedding(of) => (ColumnKind::Embedding { dimension: of.dimension }, false),
        _ => (ColumnKind::Json, false),
    }
}

/// Whether a column of type `ty` is stored sealed: a `Secret`, or an
/// `Option<Secret>` (a nullable sealed column). A secret deeper in a type
/// would sit inside a JSON column, so it is not.
pub fn is_sealed_column(ty: &Type) -> bool {
    match untainted(ty) {
        Type::Secret => true,
        Type::Option(inner) => matches!(untainted(inner), Type::Secret),
        _ => false,
    }
}

/// `ty` without `Tainted` wrappers; taint is tracked statically.
pub fn untainted(mut ty: &Type) -> &Type {
    while let Type::Tainted(inner) | Type::Uncertain(inner) = ty {
        ty = inner;
    }
    ty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_reads_back_from_its_declared_type() {
        for kind in ColumnKind::ALL.into_iter().chain([ColumnKind::Embedding { dimension: 1536 }]) {
            assert_eq!(ColumnKind::from_sql_type(&kind.sql_type()), Some(kind), "{kind:?}");
            assert_eq!(ColumnKind::from_sql_type(&kind.sql_type().to_ascii_lowercase()), Some(kind), "{kind:?}");
        }
    }

    /// An embedding's dimension is part of its declared type, and SQLite
    /// gives it blob affinity: the name holds no `INT`, `CHAR`, `CLOB`,
    /// `TEXT`, `REAL`, `FLOA` or `DOUB`.
    #[test]
    fn an_embedding_column_declares_its_dimension() {
        let kind = column_kind(&Type::Embedding(crate::types::EmbeddingOf { model: "m".into(), dimension: 3, identity: "m".into() })).0;
        assert_eq!(kind.sql_type(), "EMBEDDING BLOB(3)");
        assert_ne!(ColumnKind::from_sql_type("EMBEDDING BLOB(4)"), Some(kind), "another dimension is another type");
        for text in ["EMBEDDING BLOB()", "EMBEDDING BLOB(+3)", "EMBEDDING(3)", "EMBEDDING BLOB(03)"] {
            assert_eq!(ColumnKind::from_sql_type(text), None, "{text}");
        }
        for affinity in ["INT", "CHAR", "CLOB", "TEXT", "REAL", "FLOA", "DOUB"] {
            assert!(!kind.sql_type().contains(affinity), "{affinity}");
        }
        assert!(!kind.is_ordered() && kind.not_comparable().is_some());
    }

    #[test]
    fn text_kinds_keep_sqlite_text_affinity() {
        // SQLite gives integer affinity to any declared type containing
        // `INT`, ahead of the `TEXT` rule.
        for kind in ColumnKind::ALL.into_iter().filter(|k| k.sql_type().ends_with("TEXT")) {
            assert!(!kind.sql_type().contains("INT"), "{kind:?}");
        }
    }

    #[test]
    fn money_and_time_get_their_own_columns() {
        assert_eq!(column_kind(&Type::Decimal), (ColumnKind::Decimal, false));
        assert_eq!(column_kind(&Type::Option(Box::new(Type::Instant))), (ColumnKind::Instant, true));
        assert_eq!(column_kind(&Type::Bytes), (ColumnKind::Bytes, false));
        assert!(!ColumnKind::ZonedTime.is_ordered() && !ColumnKind::Bytes.is_ordered() && ColumnKind::Duration.is_ordered());
    }
}
