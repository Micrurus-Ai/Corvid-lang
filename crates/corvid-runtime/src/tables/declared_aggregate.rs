//! A query's aggregate stage, answered once for both tiers.
//!
//! `count`, `sum`, `min`, `max`, `keys`, `count_by`, `sum_by` and `by_key`
//! end a query chain with one value. The interpreter used to read the
//! database's answer and add the totals itself, so a built program would
//! have needed a second copy. The stage is now plain data,
//! [`DeclaredAggregate`], and [`Runtime::answer_aggregate`] is the one
//! implementation: it asks the database, adds a `Decimal` or `Duration`
//! total exactly with the crates `+` uses, and answers in public JSON.
//!
//! Two answers are not public JSON, so neither tier's order or rows are
//! changed by the crossing. A grouped stage answers its entries in the
//! database's order: a `String`-keyed map's public form is an object,
//! which would put its keys in byte order. `by_key` answers the rows as
//! stored, so each tier reads a row as it reads every other one, a sealed
//! column included.

use corvid_types::table_ops::{QueryAggregate, QueryCompare};
use serde::{Deserialize, Serialize};
use serde_json::Value as J;

use super::{json_from_column, ColumnKind, DeclaredTable, Row, TableAggregate, TableFilter, TableQuery, TableRef};
use crate::db::DbValue;
use crate::errors::RuntimeError;
use crate::Runtime;

/// An aggregate stage: what it computes, over which column, grouped by
/// which column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeclaredAggregate {
    pub op: QueryAggregate,
    /// The column `sum`, `min`, `max`, `sum_by`, `keys` and `by_key`
    /// read; `None` for `count` and `count_by`.
    pub column: Option<String>,
    /// The column `count_by` and `sum_by` group by.
    pub key: Option<String>,
}

/// What an aggregate answers.
#[derive(Debug, Clone, PartialEq)]
pub enum AggregateAnswer {
    /// The stage's value as public JSON: a count, a total, a `min` or
    /// `max` (`null` for none), or `keys`' list.
    Value(J),
    /// A grouped stage's entries, each key and value as public JSON, in
    /// the order the database gave the keys.
    Entries(Vec<(J, J)>),
    /// `by_key`'s rows as stored, in key order. Each tier reads a row and
    /// takes its key field as it reads any row.
    Rows(Vec<Row>),
}

/// Why an aggregate gave no answer.
#[derive(Debug)]
pub enum AggregateFailure {
    /// The database failed: an outage, which a `try` catches.
    Database(RuntimeError),
    /// A total left the range of its type. The run stops, as `+` stops
    /// it, with these words.
    Arithmetic(String),
    /// The program and its database disagree.
    Other(String),
}

impl From<RuntimeError> for AggregateFailure {
    fn from(error: RuntimeError) -> Self {
        Self::Database(error)
    }
}

/// How a total of a column is added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Total {
    /// By the database, which refuses one past 64 bits on both engines.
    Integer,
    /// Exactly, here, by the crate the type's `+` uses.
    Decimal,
    Duration,
}

impl DeclaredAggregate {
    /// The stage the IR holds.
    pub fn from_ir(aggregate: &corvid_ir::IrQueryAggregate) -> Self {
        Self { op: aggregate.op, column: aggregate.column.clone(), key: aggregate.key.as_ref().map(|(key, _)| key.clone()) }
    }

    fn name(&self) -> &'static str {
        self.op.name()
    }

    fn column(&self) -> Result<&str, String> {
        self.column.as_deref().ok_or_else(|| format!("`{}` names no column", self.name()))
    }

    fn key(&self) -> Result<&str, String> {
        self.key.as_deref().ok_or_else(|| format!("`{}` names no key column", self.name()))
    }
}

/// The column's place, kind and whether it may be absent.
fn column_of(table: &DeclaredTable, column: &str) -> Result<(usize, ColumnKind, bool), String> {
    let at = table.columns.iter().position(|name| name == column).ok_or_else(|| format!("table `{}` has no column `{column}`", table.name))?;
    Ok((at, table.kinds[at], table.nullable[at]))
}

/// How a total of `kind` is added, or the refusal for a column `sum`
/// cannot add.
fn total_of(name: &str, table: &DeclaredTable, column: &str) -> Result<Total, String> {
    match column_of(table, column)?.1 {
        ColumnKind::Integer => Ok(Total::Integer),
        ColumnKind::Decimal => Ok(Total::Decimal),
        ColumnKind::Duration => Ok(Total::Duration),
        kind => Err(format!("`{name}` cannot add a `{}` column", kind.type_name())),
    }
}

/// An exact running total.
enum Running {
    Decimal(corvid_decimal::Decimal),
    Duration(corvid_time::Duration),
}

impl Running {
    fn zero(total: Total) -> Self {
        match total {
            Total::Decimal => Self::Decimal(corvid_decimal::Decimal::ZERO),
            _ => Self::Duration(corvid_time::Duration::from_nanoseconds(0).expect("zero is a duration")),
        }
    }

    /// Adds a stored value, as `+` adds it.
    fn add(self, stored: &DbValue) -> Result<Self, AggregateFailure> {
        let DbValue::Text(text) = stored else {
            return Err(AggregateFailure::Other(format!("the database holds {stored:?} where an exact total's text belongs")));
        };
        let unreadable = |problem: String| AggregateFailure::Other(format!("the database holds `{text}` where a total's value belongs: {problem}"));
        Ok(match self {
            Self::Decimal(total) => {
                let value = corvid_decimal::Decimal::parse(text).map_err(|e| unreadable(e.to_string()))?;
                Self::Decimal(total.checked_add(&value).map_err(|e| AggregateFailure::Arithmetic(e.to_string()))?)
            }
            Self::Duration(total) => {
                let nanoseconds = text.parse::<i128>().map_err(|e| unreadable(e.to_string()))?;
                let value = corvid_time::Duration::from_nanoseconds(nanoseconds).map_err(|e| unreadable(e.to_string()))?;
                Self::Duration(total.checked_add(&value).map_err(|e| AggregateFailure::Arithmetic(e.to_string()))?)
            }
        })
    }

    /// The total as its public JSON, the form its column's value takes.
    fn json(self) -> Result<J, String> {
        let (kind, stored) = match self {
            Self::Decimal(total) => (ColumnKind::Decimal, total.to_string()),
            Self::Duration(total) => (ColumnKind::Duration, total.nanoseconds().to_string()),
        };
        json_from_column(kind, false, DbValue::Text(stored))
    }
}

impl Runtime {
    /// `aggregate` over the rows of `table` that `filter` keeps, the one
    /// implementation both tiers answer with.
    pub async fn answer_aggregate(
        &self,
        table: &DeclaredTable,
        target: &TableRef<'_>,
        filter: Option<TableFilter>,
        aggregate: &DeclaredAggregate,
    ) -> Result<AggregateAnswer, AggregateFailure> {
        let other = AggregateFailure::Other;
        let name = aggregate.name();
        let whole = |value: &DbValue| match value {
            DbValue::Integer(n) => Ok(J::from(*n)),
            other => Err(AggregateFailure::Other(format!("`{name}` on table `{}` read {other:?}, not a whole number", table.name))),
        };
        let one = |rows: Vec<Row>| match rows.as_slice() {
            [row] => match row.as_slice() {
                [value] => whole(value),
                _ => Err(AggregateFailure::Other(format!("`{name}` on table `{}` read more than one value", table.name))),
            },
            _ => Err(AggregateFailure::Other(format!("`{name}` on table `{}` read {} rows, not one", table.name, rows.len()))),
        };
        // A stored value of `column` as public JSON.
        let json_of = |column: &str, stored: DbValue| -> Result<J, AggregateFailure> {
            let (_, kind, nullable) = column_of(table, column).map_err(other)?;
            json_from_column(kind, nullable, stored).map_err(other)
        };
        Ok(match aggregate.op {
            QueryAggregate::Count => AggregateAnswer::Value(one(self.table_aggregate(target, filter.as_ref(), &TableAggregate::Count).await?)?),
            QueryAggregate::Sum => {
                let column = aggregate.column().map_err(other)?;
                match total_of(name, table, column).map_err(other)? {
                    Total::Integer => AggregateAnswer::Value(one(
                        self.table_aggregate(target, filter.as_ref(), &TableAggregate::SumInteger(column.to_string())).await?,
                    )?),
                    exact => {
                        let rows = self.table_aggregate(target, filter.as_ref(), &TableAggregate::Values(column.to_string())).await?;
                        let mut total = Running::zero(exact);
                        for stored in rows.iter().flatten() {
                            total = total.add(stored)?;
                        }
                        AggregateAnswer::Value(total.json().map_err(other)?)
                    }
                }
            }
            // The key column alone, in key order: the order a query's rows
            // come in without `order_by`.
            QueryAggregate::Keys => {
                let column = aggregate.column().map_err(other)?;
                let rows = self.table_aggregate(target, filter.as_ref(), &TableAggregate::Keys(column.to_string())).await?;
                let keys = rows.into_iter().flatten().map(|stored| json_of(column, stored)).collect::<Result<Vec<_>, _>>()?;
                AggregateAnswer::Value(J::Array(keys))
            }
            // The query's rows, in key order as any query without
            // `order_by` returns them.
            QueryAggregate::ByKey => {
                let query = TableQuery { filter, order: None, descending: false, take: None, nearest: None };
                AggregateAnswer::Rows(self.table_query(target, &query).await?)
            }
            QueryAggregate::CountBy | QueryAggregate::SumBy => {
                let key = aggregate.key().map_err(other)?.to_string();
                let exact = match aggregate.op {
                    QueryAggregate::CountBy => None,
                    _ => match total_of(name, table, aggregate.column().map_err(other)?).map_err(other)? {
                        Total::Integer => None,
                        exact => Some(exact),
                    },
                };
                let request = match (aggregate.op, exact) {
                    (QueryAggregate::CountBy, _) => TableAggregate::CountBy(key.clone()),
                    (_, None) => TableAggregate::SumIntegerBy { key: key.clone(), column: aggregate.column().map_err(other)?.to_string() },
                    (_, Some(_)) => TableAggregate::ValuesBy { key: key.clone(), column: aggregate.column().map_err(other)?.to_string() },
                };
                let rows = self.table_aggregate(target, filter.as_ref(), &request).await?;
                // Rows come in key order, so the entries' order is the same
                // on every run; a key read twice (only `ValuesBy` repeats
                // keys) adds to its total.
                let mut entries: Vec<(DbValue, Result<J, Running>)> = Vec::new();
                for row in rows {
                    let [stored_key, stored] =
                        <[DbValue; 2]>::try_from(row).map_err(|_| other(format!("`{name}` on table `{}` read a malformed row", table.name)))?;
                    let at = entries.iter().position(|(held, _)| *held == stored_key);
                    match (exact, at) {
                        (Some(_), Some(at)) => {
                            let (_, running) = entries.remove(at);
                            let Err(running) = running else { unreachable!("an exact total is running") };
                            entries.insert(at, (stored_key, Err(running.add(&stored)?)));
                        }
                        (Some(exact), None) => entries.push((stored_key, Err(Running::zero(exact).add(&stored)?))),
                        (None, _) => entries.push((stored_key, Ok(whole(&stored)?))),
                    }
                }
                let entries = entries
                    .into_iter()
                    .map(|(stored_key, value)| {
                        let value = match value {
                            Ok(json) => json,
                            Err(running) => running.json().map_err(other)?,
                        };
                        Ok((json_of(&key, stored_key)?, value))
                    })
                    .collect::<Result<Vec<_>, AggregateFailure>>()?;
                AggregateAnswer::Entries(entries)
            }
            QueryAggregate::Min | QueryAggregate::Max => {
                let column = aggregate.column().map_err(other)?;
                let (at, kind, nullable) = column_of(table, column).map_err(other)?;
                // The first row in the column's order whose column holds a
                // value: the same `order_by`, and the same `== None` test,
                // a query writes.
                let present = TableFilter::Not(Box::new(TableFilter::Compare { column: column.to_string(), op: QueryCompare::Eq, value: DbValue::Null }));
                let query = TableQuery {
                    filter: Some(match filter {
                        Some(condition) => TableFilter::And(Box::new(condition), Box::new(present)),
                        None => present,
                    }),
                    order: Some(column.to_string()),
                    descending: aggregate.op == QueryAggregate::Max,
                    take: Some(1),
                    nearest: None,
                };
                let rows = self.table_query(target, &query).await?;
                match rows.into_iter().next() {
                    None => AggregateAnswer::Value(J::Null),
                    Some(row) => {
                        let stored = row.into_iter().nth(at).ok_or_else(|| other(format!("a `{}` row has no `{column}`", table.name)))?;
                        AggregateAnswer::Value(json_from_column(kind, nullable, stored).map_err(other)?)
                    }
                }
            }
        })
    }
}
