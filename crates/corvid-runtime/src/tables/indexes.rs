//! Indexes derived from a table's queries (B09 P9).
//!
//! A table is private to its module, so the compiler sees every query it
//! will ever get. Each query asks the database to find rows by some
//! columns and perhaps order them by another; the index that serves it is
//! those equality columns, in declaration order, then the ordered or
//! compared column. The migration planner creates the indexes the queries
//! need and drops the ones Corvid made that no query needs any more, so
//! indexes follow the code instead of a list kept beside it.

use super::{quote, TableSchema};

/// What one query asks of the database, for choosing its index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryShape {
    /// The agent that runs the query, named in the migration.
    pub agent: String,
    /// Columns the condition requires to equal a value, joined by `and`
    /// at the top level of the condition.
    pub equal: Vec<String>,
    /// A column the condition compares with `<`, `<=`, `>` or `>=` at the
    /// top level of the condition.
    pub range: Option<String>,
    /// The column `order_by` reads.
    pub order: Option<String>,
}

/// An index a table's queries need, or one of its `unique` rules.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TableIndex {
    pub name: String,
    pub columns: Vec<String>,
    /// The agents whose queries it serves.
    pub agents: Vec<String>,
    /// Whether it enforces a `unique` rule.
    pub unique: bool,
    /// Whether it is an approximate nearest-neighbour index on an embedding
    /// column, declared `searched approximately` (embeddings E3b-3): pgvector's
    /// HNSW with cosine distance, the distance `nearest` ranks by.
    pub approximate: bool,
}

/// The longest identifier Postgres keeps; a longer one is cut short, and
/// a cut name would never match the planned one again.
const MAX_NAME: usize = 63;

/// The indexes `table` needs: one unique index per `unique` rule, then
/// one for each query. `columns` is the table's columns in declaration
/// order. A query the key or a unique index already serves, in whole or as
/// a leading part, needs none, and an index whose columns lead another's
/// is served by that one.
pub fn derive_indexes(
    table: &str,
    keys: &[String],
    unique: &[Vec<String>],
    columns: &[String],
    shapes: &[QueryShape],
) -> Result<Vec<TableIndex>, String> {
    let position = |column: &String| columns.iter().position(|c| c == column).unwrap_or(usize::MAX);
    let mut wanted: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    for shape in shapes {
        let mut index = shape.equal.clone();
        index.sort_by_key(position);
        index.dedup();
        if let Some(last) = shape.order.as_ref().or(shape.range.as_ref()) {
            if !index.contains(last) {
                index.push(last.clone());
            }
        }
        if index.is_empty() || leads(&index, keys) || unique.iter().any(|rule| leads(&index, rule)) {
            continue;
        }
        match wanted.iter_mut().find(|(columns, _)| *columns == index) {
            Some((_, agents)) => agents.push(shape.agent.clone()),
            None => wanted.push((index, vec![shape.agent.clone()])),
        }
    }
    // An index whose columns lead a longer one is served by the longer one.
    let mut kept: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    for (columns, agents) in &wanted {
        let longer = wanted.iter().find(|(other, _)| other.len() > columns.len() && leads(columns, other));
        match longer {
            Some((other, _)) => {
                let into = kept.iter_mut().find(|(c, _)| c == other);
                match into {
                    Some((_, served)) => served.extend(agents.iter().cloned()),
                    None => kept.push((other.clone(), agents.clone())),
                }
            }
            None => match kept.iter_mut().find(|(c, _)| c == columns) {
                Some((_, served)) => served.extend(agents.iter().cloned()),
                None => kept.push((columns.clone(), agents.clone())),
            },
        }
    }
    let mut indexes = kept
        .into_iter()
        .map(|(columns, mut agents)| {
            agents.sort();
            agents.dedup();
            Ok(TableIndex { name: index_name(table, "by", &columns)?, columns, agents, unique: false, approximate: false })
        })
        .collect::<Result<Vec<_>, String>>()?;
    for rule in unique {
        indexes.push(TableIndex { name: index_name(table, "unique", rule)?, columns: rule.clone(), agents: Vec::new(), unique: true, approximate: false });
    }
    indexes.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(indexes)
}

/// Whether `prefix` is `of`'s leading columns.
fn leads(prefix: &[String], of: &[String]) -> bool {
    prefix.len() <= of.len() && of[..prefix.len()] == *prefix
}

/// The start of every lookup index name Corvid makes for `table`. The
/// planner drops only indexes whose names start with it or with
/// [`unique_prefix`].
pub fn managed_prefix(table: &str) -> String {
    format!("{table}_by_")
}

/// The approximate index a `searched approximately` column gets
/// (embeddings E3b-3), named `Table_near_column`.
pub fn approximate_index(table: &str, column: &str) -> Result<TableIndex, String> {
    Ok(TableIndex {
        name: index_name(table, "near", &[column.to_string()])?,
        columns: vec![column.to_string()],
        agents: Vec::new(),
        unique: false,
        approximate: true,
    })
}

/// The start of every approximate index name Corvid makes for `table`.
pub fn approximate_prefix(table: &str) -> String {
    format!("{table}_near_")
}

/// The start of every unique index name Corvid makes for `table`.
pub fn unique_prefix(table: &str) -> String {
    format!("{table}_unique_")
}

/// `Table_by_owner_job` or `Table_unique_email`, or, past Postgres's
/// 63-byte limit, the prefix and a stable digest of the columns.
fn index_name(table: &str, kind: &str, columns: &[String]) -> Result<String, String> {
    let prefix = format!("{table}_{kind}_");
    let readable = format!("{prefix}{}", columns.join("_"));
    if readable.len() <= MAX_NAME {
        return Ok(readable);
    }
    let digest = columns.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, column| {
        column.bytes().chain(std::iter::once(0)).fold(hash, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    });
    let short = format!("{prefix}{digest:016x}");
    if short.len() <= MAX_NAME {
        Ok(short)
    } else {
        Err(format!(
            "table `{table}`: its name is too long to name an index within Postgres's 63 bytes; give the table a shorter name"
        ))
    }
}

/// The statements that bring `stored` (the names of the table's indexes,
/// as the database has them) to the indexes `table` needs, each with the
/// comment the migration shows: indexes Corvid made that no query needs
/// are dropped, and missing ones are created.
pub fn plan_index_changes(table: &TableSchema, stored: &[StoredIndex]) -> Vec<IndexChange> {
    let (lookup, unique, near) = (managed_prefix(&table.name), unique_prefix(&table.name), approximate_prefix(&table.name));
    let mut changes = Vec::new();
    // The planner's own indexes that nothing declares go; one that goes
    // serves nothing, though its columns may begin with a declared one's.
    let (dropped, kept): (Vec<&StoredIndex>, Vec<&StoredIndex>) = stored.iter().partition(|index| {
        let ours = [&lookup, &unique, &near].iter().any(|prefix| index.name.starts_with(prefix.as_str()));
        ours && !table.indexes.iter().any(|declared| declared.name == index.name)
    });
    for name in dropped.iter().map(|index| &index.name) {
        changes.push(IndexChange {
            comment: format!("`{}`: drop index `{name}`, which no query, `unique` line or `searched approximately` needs any more", table.name),
            statement: format!("DROP INDEX IF EXISTS {};", quote(name)),
            difference: format!("table `{}` has index `{name}`, which no query, `unique` line or `searched approximately` needs", table.name),
        });
    }
    for index in table.indexes.iter().filter(|index| !kept.iter().any(|candidate| candidate.serves(index))) {
        let columns = index.columns.iter().map(|c| quote(c)).collect::<Vec<_>>().join(", ");
        let listed = index.columns.join(", ");
        if index.approximate {
            changes.push(IndexChange {
                comment: format!(
                    "`{}`: approximate index on `{}`, declared `searched approximately`: faster on a large table, and can return different rows from an exact search at the margin",
                    table.name, columns
                ),
                statement: format!(
                    "CREATE INDEX IF NOT EXISTS {} ON {} USING {APPROXIMATE_METHOD} ({columns} {APPROXIMATE_OPERATOR_CLASS});",
                    quote(&index.name),
                    quote(&table.name)
                ),
                difference: format!("table `{}` has no approximate index on ({listed}), which `searched approximately` declares", table.name),
            });
            continue;
        }
        let (comment, create, difference) = if index.unique {
            (
                format!("`{}`: no two rows share ({listed})", table.name),
                "CREATE UNIQUE INDEX",
                format!("table `{}` has no unique index on ({listed}), which its `unique` line declares", table.name),
            )
        } else {
            (
                format!("`{}`: index ({listed}) for the queries in {}", table.name, agents_list(&index.agents)),
                "CREATE INDEX",
                format!("table `{}` has no index on ({listed}), which the queries in {} need", table.name, agents_list(&index.agents)),
            )
        };
        changes.push(IndexChange { comment, statement: format!("{create} IF NOT EXISTS {} ON {} ({columns});", quote(&index.name), quote(&table.name)), difference });
    }
    changes
}

/// The index method of the approximate index `searched approximately`
/// makes: pgvector's HNSW.
pub const APPROXIMATE_METHOD: &str = "hnsw";

/// The operator class the approximate index is built with: cosine
/// distance, the distance `nearest` ranks by.
pub const APPROXIMATE_OPERATOR_CLASS: &str = "vector_cosine_ops";

/// The index method that answers lookups and holds `unique` lines: the
/// B-tree, the only kind SQLite has and PostgreSQL's default.
pub const ORDERED_METHOD: &str = "btree";

/// An index as a table stores it: its name and its shape, read from the
/// engine's catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredIndex {
    pub name: String,
    /// The key columns in order; empty when any key is an expression.
    pub columns: Vec<String>,
    pub unique: bool,
    /// Whether it covers only the rows a `WHERE` picks.
    pub partial: bool,
    /// Its index method: [`ORDERED_METHOD`] on SQLite; on PostgreSQL also
    /// `hash`, `gin`, [`APPROXIMATE_METHOD`] and others.
    pub method: String,
    /// Each key's operator class, in order; empty on SQLite, which has none.
    pub operator_classes: Vec<String>,
    /// Whether every key compares as its column does: with its type's
    /// default operator class and the column's own collation.
    pub plain_keys: bool,
}

impl StoredIndex {
    /// Whether this stored index does what `declared` asks, whatever its
    /// name. A lookup is answered by any full B-tree whose keys compare as
    /// their columns do and whose columns begin with the declared ones; a
    /// `unique` line needs a unique one on exactly its columns, since one
    /// on more columns lets two rows share these; an approximate index
    /// needs HNSW with cosine distance on exactly its column.
    pub fn serves(&self, declared: &TableIndex) -> bool {
        if self.name == declared.name {
            return true;
        }
        if self.partial || self.columns.is_empty() {
            return false;
        }
        if declared.approximate {
            return self.method == APPROXIMATE_METHOD
                && self.columns == declared.columns
                && self.operator_classes.iter().map(String::as_str).eq(declared.columns.iter().map(|_| APPROXIMATE_OPERATOR_CLASS));
        }
        if self.method != ORDERED_METHOD || !self.plain_keys {
            return false;
        }
        if declared.unique {
            self.unique && self.columns == declared.columns
        } else {
            self.columns.starts_with(&declared.columns)
        }
    }
}

/// One index to create or drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexChange {
    /// What the migration does, as its comment says it.
    pub comment: String,
    /// The statement that does it.
    pub statement: String,
    /// The same, as what is stored against what is declared, for a
    /// database that is meant to be as declared already.
    pub difference: String,
}

fn agents_list(agents: &[String]) -> String {
    agents.iter().map(|agent| format!("`{agent}`")).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn shape(agent: &str, equal: &[&str], range: Option<&str>, order: Option<&str>) -> QueryShape {
        QueryShape { agent: agent.into(), equal: strings(equal), range: range.map(Into::into), order: order.map(Into::into) }
    }

    const COLUMNS: &[&str] = &["job", "owner", "paused", "budget", "revision"];

    fn derived(shapes: &[QueryShape]) -> Vec<(String, Vec<String>, Vec<String>)> {
        derive_indexes("Job", &strings(&["job"]), &[], &strings(COLUMNS), shapes)
            .unwrap()
            .into_iter()
            .map(|i| (i.name, i.columns, i.agents))
            .collect()
    }

    fn declared(columns: &[&str], unique: bool) -> TableIndex {
        TableIndex { name: "Job_by_planned".into(), columns: strings(columns), agents: strings(&["latest"]), unique, approximate: false }
    }

    fn stored(name: &str, columns: &[&str], unique: bool, partial: bool) -> StoredIndex {
        StoredIndex {
            name: name.into(),
            columns: strings(columns),
            unique,
            partial,
            method: ORDERED_METHOD.into(),
            operator_classes: Vec::new(),
            plain_keys: true,
        }
    }

    fn approximate_on(name: &str, column: &str, method: &str, class: &str) -> StoredIndex {
        StoredIndex {
            name: name.into(),
            columns: strings(&[column]),
            unique: false,
            partial: false,
            method: method.into(),
            operator_classes: strings(&[class]),
            plain_keys: false,
        }
    }

    #[test]
    fn an_approximate_index_serves_by_its_method_and_distance_whatever_its_name() {
        let near = approximate_index("Note", "body").unwrap();
        assert!(approximate_on("note_body_hnsw", "body", "hnsw", "vector_cosine_ops").serves(&near), "HNSW with cosine distance");
        assert!(!approximate_on("by_l2", "body", "hnsw", "vector_l2_ops").serves(&near), "another distance ranks other rows first");
        assert!(!approximate_on("flat", "body", "ivfflat", "vector_cosine_ops").serves(&near), "another method");
        assert!(!approximate_on("other_column", "title", "hnsw", "vector_cosine_ops").serves(&near), "another column");
        assert!(!stored("btree_on_body", &["body"], false, false).serves(&near), "a B-tree finds no nearest rows");
        let mut partial = approximate_on("some_rows", "body", "hnsw", "vector_cosine_ops");
        partial.partial = true;
        assert!(!partial.serves(&near), "a partial index answers only some rows");
        assert!(approximate_on("Note_near_body", "body", "ivfflat", "vector_l2_ops").serves(&near), "the planner's own name, as before");
    }

    #[test]
    fn a_lookup_needs_a_b_tree_that_compares_as_its_columns_do() {
        let lookup = declared(&["owner", "job"], false);
        let mut hash = stored("owner_hash", &["owner", "job"], false, false);
        hash.method = "hash".into();
        assert!(!hash.serves(&lookup), "a hash index answers no range and no order");
        let mut collated = stored("owner_collated", &["owner", "job"], false, false);
        collated.plain_keys = false;
        assert!(!collated.serves(&lookup), "keys in another collation or operator class order rows otherwise");
        assert!(!collated.serves(&declared(&["owner", "job"], true)), "and do not hold the rule as the column compares");
    }

    #[test]
    fn a_stored_index_serves_by_its_shape_whatever_its_name() {
        let lookup = declared(&["owner", "job"], false);
        assert!(stored("owner_hand_written", &["owner", "job"], false, false).serves(&lookup), "the same columns");
        assert!(stored("wider", &["owner", "job", "budget"], false, false).serves(&lookup), "more columns that begin with them");
        assert!(stored("unique_too", &["owner", "job"], true, false).serves(&lookup), "a unique index answers lookups too");
        assert!(!stored("other_order", &["job", "owner"], false, false).serves(&lookup), "another order");
        assert!(!stored("partial", &["owner", "job"], false, true).serves(&lookup), "a partial index answers only some rows");
        assert!(!stored("expression", &[], false, false).serves(&lookup), "an expression index");
        assert!(stored("Job_by_planned", &[], false, true).serves(&lookup), "the planner's own name, as before");

        let rule = declared(&["owner", "paused"], true);
        assert!(stored("hand_unique", &["owner", "paused"], true, false).serves(&rule));
        assert!(!stored("not_unique", &["owner", "paused"], false, false).serves(&rule), "a lookup index holds no rule");
        assert!(!stored("wider_unique", &["owner", "paused", "job"], true, false).serves(&rule), "lets two rows share (owner, paused)");
    }

    #[test]
    fn no_duplicate_is_planned_beside_a_hand_written_index() {
        let table = TableSchema {
            name: "Job".into(),
            keys: strings(&["job"]),
            columns: Vec::new(),
            renamed: Vec::new(),
            retired: Vec::new(),
            engine: crate::tables::TableEngine::Sqlite,
            database: "jobs".into(),
            unique: Vec::new(),
            indexes: vec![declared(&["owner", "job"], false)],
            embedding_models: Vec::new(),
            numbered: false,
        };
        assert!(plan_index_changes(&table, &[stored("owner_hand_written", &["owner", "job"], false, false)]).is_empty());
        assert_eq!(plan_index_changes(&table, &[stored("owner_only", &["owner"], false, false)]).len(), 1, "a shorter index does not serve");
    }

    /// A query that filters by fewer columns than it did gets its new index
    /// in the migration that drops the old one. The old one's columns begin
    /// with the new one's, so it seemed to serve, and was dropped with
    /// nothing made: the migrated database was then refused at the start.
    #[test]
    fn an_index_that_is_dropped_serves_nothing() {
        let named = |columns: &[&str]| format!("{}{}", managed_prefix("Job"), columns.join("_"));
        let narrow = TableIndex { name: named(&["owner"]), ..declared(&["owner"], false) };
        let table = TableSchema {
            name: "Job".into(),
            keys: strings(&["job"]),
            columns: Vec::new(),
            renamed: Vec::new(),
            retired: Vec::new(),
            engine: crate::tables::TableEngine::Sqlite,
            database: "jobs".into(),
            unique: Vec::new(),
            indexes: vec![narrow.clone()],
            embedding_models: Vec::new(),
            numbered: false,
        };
        let wide = named(&["owner", "paused"]);
        let made: Vec<String> = plan_index_changes(&table, &[stored(&wide, &["owner", "paused"], false, false)]).into_iter().map(|change| change.statement).collect();
        assert_eq!(made.len(), 2, "{made:#?}");
        assert!(made[0].starts_with("DROP INDEX") && made[0].contains(&wide), "{made:#?}");
        assert!(made[1].starts_with("CREATE INDEX") && made[1].contains(&narrow.name), "{made:#?}");
        let after = [stored(&narrow.name, &["owner"], false, false)];
        assert!(plan_index_changes(&table, &after).is_empty(), "and then nothing is left to do");
    }

    #[test]
    fn equality_columns_in_declaration_order_then_the_ordered_column() {
        let indexes = derived(&[shape("latest", &["paused", "owner"], None, Some("budget"))]);
        assert_eq!(indexes, [("Job_by_owner_paused_budget".into(), strings(&["owner", "paused", "budget"]), strings(&["latest"]))]);
    }

    #[test]
    fn the_key_serves_its_own_lookups() {
        assert!(derived(&[shape("get", &["job"], None, None), shape("all", &[], None, Some("job"))]).is_empty());
        assert!(derived(&[shape("all", &[], None, None)]).is_empty());
    }

    #[test]
    fn a_leading_index_is_served_by_the_longer_one() {
        let indexes = derived(&[shape("mine", &["owner"], None, None), shape("latest", &["owner"], None, Some("job"))]);
        assert_eq!(indexes, [("Job_by_owner_job".into(), strings(&["owner", "job"]), strings(&["latest", "mine"]))]);
    }

    #[test]
    fn a_range_column_comes_last_when_nothing_is_ordered() {
        let indexes = derived(&[shape("cheap", &["owner"], Some("budget"), None)]);
        assert_eq!(indexes[0].1, strings(&["owner", "budget"]));
    }

    #[test]
    fn a_unique_rule_is_a_unique_index_that_also_serves_lookups() {
        let rule = vec![strings(&["owner", "budget"])];
        let indexes = derive_indexes("Job", &strings(&["job"]), &rule, &strings(COLUMNS), &[shape("mine", &["owner"], None, None)]).unwrap();
        assert_eq!(indexes.len(), 1, "{indexes:?}");
        assert_eq!((indexes[0].name.as_str(), indexes[0].unique), ("Job_unique_owner_budget", true));
    }

    #[test]
    fn long_names_stay_within_postgres_limits_and_are_stable() {
        let long = "a_column_with_a_name_long_enough_to_push_past_the_limit";
        let columns = strings(&["job", long, "other_long_column_name"]);
        let shapes = [shape("q", &[long, "other_long_column_name"], None, None)];
        let first = derive_indexes("Job", &strings(&["job"]), &[], &columns, &shapes).unwrap();
        let again = derive_indexes("Job", &strings(&["job"]), &[], &columns, &shapes).unwrap();
        assert!(first[0].name.len() <= MAX_NAME && first[0].name.starts_with("Job_by_"), "{}", first[0].name);
        assert_eq!(first, again);
    }
}
