//! A declared query as plain data: `Book.where(b -> b.copies < 2)
//! .order_by(b -> b.title).take(10)` with its values left as holes.
//!
//! The compiler reads a query's condition when it lowers the program, so
//! what runs is a condition over columns and the values the agent computes
//! for it, in the order `corvid_ir::table_query_operands` gives them. This
//! is that condition owned and written as JSON: the interpreter makes one
//! from the IR, the compiler writes the same one into a built program, and
//! both turn it into the [`TableFilter`] the database runs with
//! [`DeclaredQuery::filter`]. Each tier supplies only how its own value
//! becomes a column value ([`QueryOperands`]).

use corvid_ir::{IrTable, IrTableFilter, IrType};
use corvid_types::table_ops::{QueryCompare, QueryTextTest};
use serde::{Deserialize, Serialize};

use super::{ColumnKind, DeclaredTable, InnerQuery, TableFilter, TableQuery, MOST_LIST_VALUES};
use crate::db::DbValue;

/// A query chain that answers rows: its condition, its order, and whether
/// a `take` count follows the condition's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclaredQuery {
    /// `None` for `all()`.
    pub filter: Option<DeclaredFilter>,
    /// The column `order_by` reads.
    pub order: Option<String>,
    pub descending: bool,
    /// Whether the chain ends in `take(n)`, whose count is the last value.
    pub take: bool,
    /// The aggregate stage that ends the chain, if any: then the query
    /// answers that one value, and `order` and `take` do not apply.
    #[serde(default)]
    pub aggregate: Option<super::DeclaredAggregate>,
    /// The embedding column a `nearest` stage ranks by, if any: its vector
    /// comes after the condition's values and before `take`'s count, and
    /// the query is answered by `Runtime::answer_nearest`.
    #[serde(default)]
    pub nearest: Option<String>,
}

/// A `where` condition whose compared values are holes, filled in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DeclaredFilter {
    Const(bool),
    /// A `Bool` column read on its own.
    Column(String),
    And(Box<DeclaredFilter>, Box<DeclaredFilter>),
    Or(Box<DeclaredFilter>, Box<DeclaredFilter>),
    Not(Box<DeclaredFilter>),
    /// The column compared with the next value.
    Compare { column: String, op: QueryCompare },
    /// A string test of the column against the next value.
    Text { column: String, test: QueryTextTest },
    /// The column holds one of the next value, a list.
    InList { column: String },
    /// The column holds one of another table's keys, under that table's
    /// own condition, whose values come next.
    InQuery { column: String, table: Box<DeclaredTable>, filter: Option<Box<DeclaredFilter>> },
}

/// How a tier's computed values become column values, taken one at a time
/// in the order the query's holes ask for them.
pub trait QueryOperands {
    /// The next value, compared with `column` of `table`.
    fn value(&mut self, table: &DeclaredTable, column: &str) -> Result<DbValue, String>;
    /// The next value, a list, each item compared with `column` of
    /// `table`. Refused by name when the value is not a list.
    fn list(&mut self, table: &DeclaredTable, column: &str) -> Result<Vec<DbValue>, String>;
    /// The next value, `take`'s count.
    fn count(&mut self) -> Result<i64, String>;
    /// The next value, the vector a `nearest` stage ranks against. Only a
    /// built program's operands carry one; the interpreter ranks with the
    /// vector it holds.
    fn vector(&mut self) -> Result<Vec<f32>, String> {
        Err("this query has no vector to rank against".to_string())
    }
}

/// A value compared with a column of `kind`. A `Float` compared with an
/// `Int` column stays a float, so the database compares the two as
/// numbers, as the agent would; anything else is stored the way the
/// column is, by `as_column`.
pub fn compared_value(
    kind: ColumnKind,
    float: Option<f64>,
    as_column: impl FnOnce() -> Result<DbValue, String>,
) -> Result<DbValue, String> {
    match (kind, float) {
        (ColumnKind::Integer, Some(f)) => Ok(DbValue::Float(f)),
        _ => as_column(),
    }
}

/// The refusal for a `contains` list longer than one query sends.
fn too_many_values(column: &str, given: usize) -> String {
    format!("`contains` on column `{column}` was given {given} values; a query sends at most {MOST_LIST_VALUES} to the database")
}

impl DeclaredQuery {
    /// The query `filter`, `order`, `descending` and `take` describe on
    /// `table`. `records` finds the record of an inner query's table.
    pub fn from_ir<'a>(
        filter: Option<&IrTableFilter>,
        order: Option<&str>,
        descending: bool,
        take: bool,
        aggregate: Option<&corvid_ir::IrQueryAggregate>,
        records: &dyn Fn(&IrTable) -> Option<&'a IrType>,
    ) -> Result<Self, String> {
        Ok(Self {
            filter: filter.map(|filter| DeclaredFilter::from_ir(filter, records)).transpose()?,
            order: order.map(str::to_string),
            descending,
            take,
            aggregate: aggregate.map(super::DeclaredAggregate::from_ir),
            nearest: None,
        })
    }

    /// The query the database runs, its holes filled from `operands`, the
    /// condition's values first, then a `nearest` stage's vector, then
    /// `take`'s count. A `nearest` stage's model identity is left for
    /// `Runtime::answer_nearest` to fill from the column's model.
    pub fn query(&self, table: &DeclaredTable, operands: &mut dyn QueryOperands) -> Result<TableQuery, String> {
        let filter = self.filter.as_ref().map(|filter| filter.filter(table, operands)).transpose()?;
        let nearest = match &self.nearest {
            Some(column) => Some(super::NearestOrder { column: column.clone(), vector: operands.vector()?, identity: String::new() }),
            None => None,
        };
        let take = if self.take { Some(operands.count()?) } else { None };
        Ok(TableQuery { filter, order: self.order.clone(), descending: self.descending, take, nearest })
    }
}

impl DeclaredFilter {
    /// The condition the IR holds, with its values left as holes.
    pub fn from_ir<'a>(filter: &IrTableFilter, records: &dyn Fn(&IrTable) -> Option<&'a IrType>) -> Result<Self, String> {
        let boxed = |filter: &IrTableFilter| Self::from_ir(filter, records).map(Box::new);
        Ok(match filter {
            IrTableFilter::Const(b) => Self::Const(*b),
            IrTableFilter::Column(column) => Self::Column(column.clone()),
            IrTableFilter::And(left, right) => Self::And(boxed(left)?, boxed(right)?),
            IrTableFilter::Or(left, right) => Self::Or(boxed(left)?, boxed(right)?),
            IrTableFilter::Not(inner) => Self::Not(boxed(inner)?),
            IrTableFilter::Compare { column, op, .. } => Self::Compare { column: column.clone(), op: *op },
            IrTableFilter::Text { column, test, .. } => Self::Text { column: column.clone(), test: *test },
            IrTableFilter::InList { column, .. } => Self::InList { column: column.clone() },
            IrTableFilter::InQuery { column, inner } => {
                let record = records(&inner.table).ok_or_else(|| format!("table `{}` has no record type", inner.table.name))?;
                Self::InQuery {
                    column: column.clone(),
                    table: Box::new(DeclaredTable::from_ir(&inner.table, record)),
                    filter: inner.filter.as_ref().map(boxed).transpose()?,
                }
            }
        })
    }

    /// The condition with its values filled in, in order, as `table`'s
    /// columns store them.
    pub fn filter(&self, table: &DeclaredTable, operands: &mut dyn QueryOperands) -> Result<TableFilter, String> {
        Ok(match self {
            Self::Const(b) => TableFilter::Const(*b),
            Self::Column(column) => TableFilter::Column(column.clone()),
            Self::And(left, right) => {
                let left = left.filter(table, operands)?;
                TableFilter::And(Box::new(left), Box::new(right.filter(table, operands)?))
            }
            Self::Or(left, right) => {
                let left = left.filter(table, operands)?;
                TableFilter::Or(Box::new(left), Box::new(right.filter(table, operands)?))
            }
            Self::Not(inner) => TableFilter::Not(Box::new(inner.filter(table, operands)?)),
            Self::Compare { column, op } => {
                TableFilter::Compare { column: column.clone(), op: *op, value: operands.value(table, column)? }
            }
            Self::Text { column, test } => {
                TableFilter::Text { column: column.clone(), test: *test, value: operands.value(table, column)? }
            }
            Self::InList { column } => {
                let values = operands.list(table, column)?;
                if values.len() > MOST_LIST_VALUES {
                    return Err(too_many_values(column, values.len()));
                }
                TableFilter::In { column: column.clone(), values }
            }
            Self::InQuery { column, table: inner, filter } => {
                let [key] = inner.keys.as_slice() else {
                    return Err(format!("`keys` needs table `{}` keyed by one column", inner.name));
                };
                let filter = filter.as_ref().map(|condition| condition.filter(inner, operands)).transpose()?;
                TableFilter::InQuery {
                    column: column.clone(),
                    inner: Box::new(InnerQuery {
                        table: inner.name.clone(),
                        key: key.clone(),
                        columns: inner.columns.clone(),
                        kinds: inner.kinds.clone(),
                        filter,
                    }),
                }
            }
        })
    }
}

/// A list longer than one query sends is refused before its items are
/// converted, on the tier that holds the list.
pub fn refuse_too_many_values(column: &str, given: usize) -> Result<(), String> {
    if given > MOST_LIST_VALUES {
        return Err(too_many_values(column, given));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::DeclaredDatabase;
    use corvid_ast::DatabaseLocation;

    fn book() -> DeclaredTable {
        DeclaredTable {
            name: "Book".into(),
            keys: vec!["isbn".into()],
            columns: vec!["isbn".into(), "copies".into(), "revision".into()],
            kinds: vec![ColumnKind::Text, ColumnKind::Integer, ColumnKind::Integer],
            nullable: vec![false, false, false],
            unique: Vec::new(),
            grounded: false,
            embedding_models: Vec::new(),
            json_names: Default::default(),
            database: DeclaredDatabase {
                name: "shelf".into(),
                engine: "sqlite".into(),
                location: DatabaseLocation::Path("shelf.sqlite".into()),
                tls: None,
                connections: None,
                encryption_key_secret: None,
                encryption_previous_secret: None,
            },
        }
    }

    /// Operands as plain integers, naming the column each was asked for.
    struct Numbers(std::vec::IntoIter<i64>, Vec<String>);

    impl QueryOperands for Numbers {
        fn value(&mut self, table: &DeclaredTable, column: &str) -> Result<DbValue, String> {
            self.1.push(format!("{}.{column}", table.name));
            self.0.next().map(DbValue::Integer).ok_or_else(|| "a query condition is missing a value".into())
        }
        fn list(&mut self, table: &DeclaredTable, column: &str) -> Result<Vec<DbValue>, String> {
            let n = self.0.next().ok_or("missing")?;
            self.1.push(format!("{}.{column}[]", table.name));
            Ok((0..n).map(DbValue::Integer).collect())
        }
        fn count(&mut self) -> Result<i64, String> {
            self.0.next().ok_or_else(|| "missing".into())
        }
    }

    /// The holes are filled left to right, an inner query's against its
    /// own table, and `take`'s count last; the query reads back from JSON
    /// as written.
    #[test]
    fn holes_are_filled_in_order_and_the_query_reads_back() {
        let mut inner = book();
        inner.name = "Hold".into();
        let declared = DeclaredQuery {
            filter: Some(DeclaredFilter::And(
                Box::new(DeclaredFilter::Compare { column: "copies".into(), op: QueryCompare::Lt }),
                Box::new(DeclaredFilter::InQuery {
                    column: "isbn".into(),
                    table: Box::new(inner),
                    filter: Some(Box::new(DeclaredFilter::Compare { column: "copies".into(), op: QueryCompare::Gt })),
                }),
            )),
            order: Some("copies".into()),
            descending: true,
            take: true,
            aggregate: None,
            nearest: None,
        };
        let written = serde_json::to_string(&declared).unwrap();
        assert_eq!(serde_json::from_str::<DeclaredQuery>(&written).unwrap(), declared);
        let mut operands = Numbers(vec![2, 5, 10].into_iter(), Vec::new());
        let query = declared.query(&book(), &mut operands).unwrap();
        assert_eq!(operands.1, ["Book.copies", "Hold.copies"]);
        assert_eq!(query.take, Some(10));
        assert_eq!((query.order.as_deref(), query.descending), (Some("copies"), true));
    }

    #[test]
    fn a_list_longer_than_one_query_sends_is_refused_by_name() {
        let declared = DeclaredFilter::InList { column: "copies".into() };
        let mut operands = Numbers(vec![MOST_LIST_VALUES as i64 + 1].into_iter(), Vec::new());
        let refused = declared.filter(&book(), &mut operands).unwrap_err();
        assert!(refused.contains("a query sends at most 10000 to the database"), "{refused}");
    }

    #[test]
    fn a_float_against_an_int_column_stays_a_float() {
        assert_eq!(compared_value(ColumnKind::Integer, Some(1.5), || unreachable!()), Ok(DbValue::Float(1.5)));
        assert_eq!(compared_value(ColumnKind::Real, Some(1.5), || Ok(DbValue::Float(1.5))), Ok(DbValue::Float(1.5)));
    }
}
