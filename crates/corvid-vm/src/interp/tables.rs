//! Table operations in the interpreter (B09).
//!
//! The runtime runs the SQL; this module converts interpreter values to
//! and from the column values it stores. Scalars map to SQLite columns
//! directly, `Option` maps to a nullable column, and every other field
//! type is stored as its public JSON text, so a record or list field
//! reads back exactly as the public mapping decodes it.

use super::Interpreter;
use crate::errors::{InterpError, InterpErrorKind};
use crate::public_json::{
    decode_public_json, decode_public_json_text, encode_public_json, encode_public_json_text, UnknownFields,
};
use crate::value::{BoxedValue, StructValue, Value};
use corvid_ast::Span;
use corvid_ir::{IrTable, IrTableFilter, IrType};
use corvid_runtime::db::DbValue;
use corvid_runtime::tables::{
    column_kind, parse_zoned_time_column_text, untainted, zoned_time_column_text, ColumnKind, Row, TableEngine, TableFilter,
    TableQuery, TableRef,
};
use corvid_types::{TableOp, Type};
use std::sync::Arc;

/// The rows a live subscription re-checks after a commit (live L2): the
/// entry agent's query on `table` reads only the rows with these keys,
/// under the query's own condition and order, so the database still
/// decides which of them match. Each key is a
/// [`corvid_runtime::tables::LiveRow::key`] text.
#[derive(Debug, Clone)]
pub struct WrittenKeys {
    pub table: String,
    pub keys: Vec<String>,
}

impl<'ir> Interpreter<'ir> {
    pub(super) async fn eval_table_op(
        &mut self,
        op: TableOp,
        table: &IrTable,
        args: Vec<Value>,
        span: Span,
    ) -> Result<Value, InterpError> {
        let fail = |message: String| InterpError::new(InterpErrorKind::Other(message), span);
        // `get` takes the key's values; the other operations take one row.
        let arg = args.first().cloned().unwrap_or(Value::Nothing);
        let record = *self
            .types_by_id
            .get(&table.def_id)
            .ok_or_else(|| fail(format!("table `{}` has no record type", table.name)))?;
        let kinds = column_kinds(record);
        let target = table_target(table, &kinds, self.table_transaction.as_deref()).map_err(fail)?;
        self.check_embedding_models(record, &target).await.map_err(fail)?;
        let runtime_error = |e| InterpError::new(InterpErrorKind::Runtime(e), span);
        Ok(match op {
            TableOp::Get => {
                let key = table
                    .keys
                    .iter()
                    .zip(&args)
                    .map(|(key, value)| {
                        let field = record
                            .fields
                            .iter()
                            .find(|f| f.name == *key)
                            .ok_or_else(|| format!("table `{}` has no key field `{key}`", table.name))?;
                        self.to_column(value, &field.ty)
                    })
                    .collect::<Result<Vec<_>, String>>()
                    .map_err(fail)?;
                match self.runtime.table_get(&target, key).await.map_err(runtime_error)? {
                    Some(row) => {
                        let row = self.row_value(record, table, row).map_err(fail)?;
                        let read = if op.yields_grounded_row(table.grounded) {
                            self.grounded_by_its_row(record, table, row, corvid_runtime::now_ms()).map_err(fail)?
                        } else {
                            row
                        };
                        Value::OptionSome(BoxedValue::new(read))
                    }
                    None => Value::OptionNone,
                }
            }
            // `Card.add(title, column)`: the row's fields without its
            // numbered key. The database gives the number in the statement
            // that stores the row (a key the table numbers).
            TableOp::Add => {
                let key = table.keys.first().ok_or_else(|| fail(format!("table `{}` has no key", table.name)))?;
                let revision = corvid_ast::TableDecl::REVISION_FIELD;
                let given_fields: Vec<&corvid_ir::IrField> =
                    record.fields.iter().filter(|field| field.name != *key && field.name != revision).collect();
                if given_fields.len() != args.len() {
                    return Err(fail(format!("`{}.add` takes {} values and was given {}", table.name, given_fields.len(), args.len())));
                }
                let mut values = Vec::with_capacity(args.len());
                for (field, value) in given_fields.iter().zip(&args) {
                    // Every value of a refined field holds its rule, however
                    // the row is made.
                    self.hold_field(&record.name, field, value, span).await?;
                    values.push(self.to_column(value, &field.ty).map_err(fail)?);
                }
                // Holding a field's rule may run the program, so the
                // table is addressed again once that is done.
                let target = table_target(table, &kinds, self.table_transaction.as_deref()).map_err(fail)?;
                let outcome = self.runtime.table_add(&target, values).await.map_err(runtime_error)?;
                let log = self.runtime.change_log().cloned();
                match outcome {
                    Ok(stored) => {
                        let stored = self.row_value(record, table, stored).map_err(fail)?;
                        if let Some(log) = &log {
                            self.record_change(log, record, table, corvid_runtime::change_log::ChangeKind::Inserted, None, &stored).map_err(fail)?;
                        }
                        // Nothing can refuse a new row unless the table
                        // declares values no two rows may share.
                        if table.unique.is_empty() { stored } else { Value::ResultOk(BoxedValue::new(stored)) }
                    }
                    Err(conflict) if !table.unique.is_empty() => {
                        let case = conflict.case();
                        let row = conflict.into_row().map(|row| self.row_value(record, table, row)).transpose().map_err(fail)?;
                        Value::ResultErr(BoxedValue::new(Value::conflict(case, row)))
                    }
                    Err(_) => return Err(fail(format!("`{}.add` was refused, and the table declares nothing that could refuse it", table.name))),
                }
            }
            TableOp::Insert | TableOp::Save | TableOp::Delete => {
                // A write takes a grounded row where it takes a row: the
                // row's source is that very row, so nothing is laundered
                // (grounded reads GR-2).
                let arg = match arg {
                    Value::Grounded(grounded) => grounded.inner.get(),
                    plain => plain,
                };
                let row = self.value_row(record, table, &arg).map_err(fail)?;
                // How live subscriptions identify the row (B14), so the
                // commit can name it and the revision it reached.
                let key = self.live_key(record, table, &arg).map_err(fail)?;
                let target = TableRef { row_key: Some(&key), ..target };
                // A reversible action's run records each row it changes
                // (agent activity AA-2): a save reads the stored row first.
                let log = self.runtime.change_log().cloned();
                let before = match (&log, op) {
                    (Some(_), TableOp::Save) => {
                        let key_json: serde_json::Value = serde_json::from_str(&key).map_err(|e| fail(e.to_string()))?;
                        self.row_by_key(record, table, &target, &key_json).await.map_err(fail)?
                    }
                    _ => None,
                };
                let outcome = match op {
                    TableOp::Insert => self.runtime.table_insert(&target, row).await,
                    TableOp::Save => self.runtime.table_save(&target, row).await,
                    _ => self.runtime.table_delete(&target, row).await,
                };
                match outcome.map_err(runtime_error)? {
                    Ok(stored) => {
                        let stored = self.row_value(record, table, stored).map_err(fail)?;
                        if let Some(log) = &log {
                            let kind = match op {
                                TableOp::Insert => corvid_runtime::change_log::ChangeKind::Inserted,
                                TableOp::Save => corvid_runtime::change_log::ChangeKind::Saved,
                                _ => corvid_runtime::change_log::ChangeKind::Deleted,
                            };
                            let before = if matches!(op, TableOp::Delete) { Some(&stored) } else { before.as_ref() };
                            self.record_change(log, record, table, kind, before, &stored).map_err(fail)?;
                        }
                        Value::ResultOk(BoxedValue::new(stored))
                    }
                    Err(conflict) => {
                        let case = conflict.case();
                        let row = conflict.into_row().map(|row| self.row_value(record, table, row)).transpose().map_err(fail)?;
                        Value::ResultErr(BoxedValue::new(Value::conflict(case, row)))
                    }
                }
            }
        })
    }

    /// A query chain (B09 P2). `operands` are the evaluated `where`
    /// values, the vector a `nearest` ranks against, then the `take` count
    /// if there is one, in the order `corvid_ir::table_query_operands`
    /// gives them. `ranked_by` is the embedding column a `nearest` reads.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn eval_table_query(
        &mut self,
        table: &IrTable,
        filter: Option<&IrTableFilter>,
        order: Option<&str>,
        descending: bool,
        ranked_by: Option<&str>,
        operands: Vec<Value>,
        span: Span,
    ) -> Result<Value, InterpError> {
        let fail = |message: String| InterpError::new(InterpErrorKind::Other(message), span);
        let record = *self
            .types_by_id
            .get(&table.def_id)
            .ok_or_else(|| fail(format!("table `{}` has no record type", table.name)))?;
        let mut operands = operands.into_iter();
        let mut filter = match filter {
            Some(filter) => Some(self.table_filter(record, filter, &mut operands).map_err(fail)?),
            None => None,
        };
        if let Some(written) = self.written_keys.as_ref().filter(|w| w.table == table.name) {
            let only = self.written_keys_filter(record, table, &written.keys).map_err(fail)?;
            filter = Some(match filter {
                Some(condition) => TableFilter::And(Box::new(condition), Box::new(only)),
                None => only,
            });
        }
        let against = match ranked_by {
            Some(_) => match operands.next() {
                Some(Value::Tensor(vector)) => Some(vector),
                Some(other) => return Err(fail(format!("`nearest` ranks against an embedding, got {}", other.type_name()))),
                None => return Err(fail("`nearest` has no vector to rank against".to_string())),
            },
            None => None,
        };
        let take = match operands.next() {
            Some(Value::Int(n)) => Some(n),
            Some(other) => return Err(fail(format!("`take` needs an Int, got {}", other.type_name()))),
            None => None,
        };
        if let (Some(column), Some(against)) = (ranked_by, against) {
            return self.eval_nearest(record, table, filter, column, &against, take, span).await;
        }
        let query = TableQuery { filter, order: order.map(str::to_string), descending, take, nearest: None };
        let kinds = column_kinds(record);
        let target = table_target(table, &kinds, self.table_transaction.as_deref()).map_err(fail)?;
        self.check_embedding_models(record, &target).await.map_err(fail)?;
        let rows = self
            .runtime
            .table_query(&target, &query)
            .await
            .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
        let read_at = corvid_runtime::now_ms();
        let items = rows
            .into_iter()
            .map(|row| {
                let row = self.row_value(record, table, row)?;
                // Every row read from a `grounded` table carries its row
                // as a source (grounded reads GR-2).
                if table.grounded {
                    self.grounded_by_its_row(record, table, row, read_at)
                } else {
                    Ok(row)
                }
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(fail)?;
        Ok(Value::List(crate::value::ListValue::new(items)))
    }

    /// The source a row of a `grounded` table is: the table and the row's
    /// key, as pages and the live feed name it (embeddings E4c-1).
    fn row_source(&self, record: &IrType, table: &IrTable, row: &Value) -> Result<String, String> {
        Ok(format!("{}{}", table.name, self.live_key(record, table, row)?))
    }

    /// `row`, read from a `grounded` table, grounded by itself.
    fn grounded_by_its_row(&self, record: &IrType, table: &IrTable, row: Value, read_at: u64) -> Result<Value, String> {
        let source = self.row_source(record, table, &row)?;
        Ok(Value::Grounded(crate::value::GroundedValue::new(row, crate::ProvenanceChain::with_retrieval(&source, read_at))))
    }

    /// `nearest` (embeddings E2c): every row the `where` keeps, read in key
    /// order (each stored vector checked against its model as it is read),
    /// ranked by cosine similarity to `against`, best first, then `take`n.
    /// Exact: the whole candidate set is scored.
    #[allow(clippy::too_many_arguments)]
    async fn eval_nearest(
        &mut self,
        record: &IrType,
        table: &IrTable,
        filter: Option<TableFilter>,
        column: &str,
        against: &corvid_models::TensorValue,
        take: Option<i64>,
        span: Span,
    ) -> Result<Value, InterpError> {
        let fail = |message: String| InterpError::new(InterpErrorKind::Other(message), span);
        if let Some(count) = take {
            corvid_runtime::tables::refuse_negative_take(&table.name, count).map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
        }
        let corvid_models::TensorData::Float32(query) = &against.data else {
            return Err(fail("`nearest` ranks against an embedding of 32-bit floats".to_string()));
        };
        let kinds = column_kinds(record);
        let target = table_target(table, &kinds, self.table_transaction.as_deref()).map_err(fail)?;
        self.check_embedding_models(record, &target).await.map_err(fail)?;
        // The database ranks and takes on both engines, so only the best
        // rows are read; each score is then computed below, by the one
        // formula. The query's model identity lets SQLite refuse a stored
        // vector of another model even in a row it does not return.
        let model = record
            .fields
            .iter()
            .find(|field| field.name == column)
            .and_then(|field| match untainted(&field.ty) {
                Type::Embedding(of) => Some(of.model.clone()),
                Type::Option(inner) => match untainted(inner) {
                    Type::Embedding(of) => Some(of.model.clone()),
                    _ => None,
                },
                _ => None,
            })
            .ok_or_else(|| fail(format!("column `{column}` of table `{}` holds no embedding", record.name)))?;
        let identity = self.embedding_identity(&model).map_err(fail)?;
        let table_query = TableQuery {
            filter,
            order: None,
            descending: false,
            take,
            nearest: Some(corvid_runtime::tables::NearestOrder { column: column.to_string(), vector: query.clone(), identity }),
        };
        let rows = self
            .runtime
            .table_query(&target, &table_query)
            .await
            .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
        let mut candidates = Vec::with_capacity(rows.len());
        for row in rows {
            let item = self.row_value(record, table, row).map_err(fail)?;
            let Value::Struct(fields) = &item else { return Err(fail(format!("a `{}` row is not a record", record.name))) };
            let vector = match fields.get_field(column) {
                Some(Value::Tensor(tensor)) => match &tensor.data {
                    corvid_models::TensorData::Float32(values) => values.clone(),
                    _ => return Err(fail(format!("column `{column}` of table `{}` holds no embedding", record.name))),
                },
                // A row whose optional embedding is not made yet is not a
                // candidate: it has no position to be near.
                Some(Value::OptionNone) => continue,
                Some(Value::OptionSome(payload)) => match payload.get() {
                    Value::Tensor(tensor) => match &tensor.data {
                        corvid_models::TensorData::Float32(values) => values.clone(),
                        _ => return Err(fail(format!("column `{column}` of table `{}` holds no embedding", record.name))),
                    },
                    _ => return Err(fail(format!("column `{column}` of table `{}` holds no embedding", record.name))),
                },
                _ => return Err(fail(format!("column `{column}` of table `{}` holds no embedding", record.name))),
            };
            candidates.push((item, vector));
        }
        let take = take.map(|count| usize::try_from(count).unwrap_or(usize::MAX));
        let ranked = corvid_runtime::tables::rank_nearest(query, candidates, take)
            .map_err(|reason| fail(format!("`{}.nearest` by `{column}`: {reason}", record.name)))?;
        let fields: Vec<String> = corvid_types::Type::ranked_fields(&Type::Unknown).iter().map(|(name, _)| name.to_string()).collect();
        let retrieved_at = corvid_runtime::now_ms();
        let items = ranked
            .into_iter()
            .map(|(item, score)| {
                // A `grounded` table holds retrieved knowledge (embeddings
                // E4c-1): each result's source is its row, named by the
                // table and the key as pages and the live feed name it.
                let source = if table.grounded { Some(self.row_source(record, table, &item).map_err(fail)?) } else { None };
                let result = Value::Struct(StructValue::new(
                    corvid_types::RANKED_TYPE_ID,
                    "Ranked",
                    fields.iter().cloned().zip([item, Value::Float(score)]).collect::<Vec<_>>(),
                ));
                Ok(match source {
                    Some(source) => Value::Grounded(crate::value::GroundedValue::new(
                        result,
                        crate::ProvenanceChain::with_retrieval(&source, retrieved_at),
                    )),
                    None => result,
                })
            })
            .collect::<Result<Vec<_>, InterpError>>()?;
        Ok(Value::List(crate::value::ListValue::new(items)))
    }

    /// A query that ends in an aggregate (J1). `count` and an `Int` `sum`
    /// run in the database; a `Decimal` or `Duration` `sum` reads the
    /// column alone and adds it with Corvid's own checked `+`, so the total
    /// is exact; `min` and `max` are the first row in the column's order
    /// among those with a value, so the database's own order decides.
    pub(super) async fn eval_table_aggregate(
        &mut self,
        table: &IrTable,
        filter: Option<&IrTableFilter>,
        aggregate: &corvid_ir::IrQueryAggregate,
        operands: Vec<Value>,
        span: Span,
    ) -> Result<Value, InterpError> {
        use corvid_runtime::tables::TableAggregate;
        use corvid_types::table_ops::QueryAggregate;
        let fail = |message: String| InterpError::new(InterpErrorKind::Other(message), span);
        let runtime_error = |e| InterpError::new(InterpErrorKind::Runtime(e), span);
        let record = *self
            .types_by_id
            .get(&table.def_id)
            .ok_or_else(|| fail(format!("table `{}` has no record type", table.name)))?;
        let mut operands = operands.into_iter();
        let filter = match filter {
            Some(filter) => Some(self.table_filter(record, filter, &mut operands).map_err(fail)?),
            None => None,
        };
        let kinds = column_kinds(record);
        let target = table_target(table, &kinds, self.table_transaction.as_deref()).map_err(fail)?;
        self.check_embedding_models(record, &target).await.map_err(fail)?;
        let name = aggregate.op.name();
        let column = || aggregate.column.clone().ok_or_else(|| fail(format!("`{name}` names no column")));
        let column_ty = aggregate.column_ty.clone().unwrap_or(Type::Unknown);
        let whole = |value: &DbValue| match value {
            DbValue::Integer(n) => Ok(Value::Int(*n)),
            other => Err(fail(format!("`{name}` on table `{}` read {other:?}, not a whole number", table.name))),
        };
        let one = |rows: Vec<Row>| match rows.as_slice() {
            [row] => match row.as_slice() {
                [value] => whole(value),
                _ => Err(fail(format!("`{name}` on table `{}` read more than one value", table.name))),
            },
            _ => Err(fail(format!("`{name}` on table `{}` read {} rows, not one", table.name, rows.len()))),
        };
        // An exact total adds with Corvid's own checked `+`.
        let zero = || match untainted(&column_ty) {
            Type::Decimal => Ok(Value::Decimal(corvid_decimal::Decimal::parse("0").map_err(|e| fail(e.to_string()))?)),
            Type::Duration => Ok(Value::Duration(corvid_time::Duration::from_nanoseconds(0).map_err(|e| fail(e.to_string()))?)),
            other => Err(fail(format!("`{name}` cannot add a `{}` column", self.ir.type_name(other)))),
        };
        let integer_total = matches!(untainted(&column_ty), Type::Int);
        match aggregate.op {
            QueryAggregate::Count => {
                one(self.runtime.table_aggregate(&target, filter.as_ref(), &TableAggregate::Count).await.map_err(runtime_error)?)
            }
            QueryAggregate::Sum if integer_total => one(
                self.runtime
                    .table_aggregate(&target, filter.as_ref(), &TableAggregate::SumInteger(column()?))
                    .await
                    .map_err(runtime_error)?,
            ),
            QueryAggregate::Sum => {
                let rows = self
                    .runtime
                    .table_aggregate(&target, filter.as_ref(), &TableAggregate::Values(column()?))
                    .await
                    .map_err(runtime_error)?;
                let mut total = zero()?;
                for stored in rows.into_iter().flatten() {
                    let value = self.from_column(stored, &column_ty).map_err(fail)?;
                    total = super::eval_binop(corvid_ast::BinaryOp::Add, total, value, span, false)?;
                }
                Ok(total)
            }
            // The key column alone, in key order: the order a query's rows
            // come in without `order_by`.
            QueryAggregate::Keys => {
                let rows = self
                    .runtime
                    .table_aggregate(&target, filter.as_ref(), &TableAggregate::Keys(column()?))
                    .await
                    .map_err(runtime_error)?;
                let keys = rows
                    .into_iter()
                    .flatten()
                    .map(|stored| self.from_column(stored, &column_ty))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(fail)?;
                Ok(Value::List(crate::value::ListValue::new(keys)))
            }
            // The query's rows, in key order as any query without
            // `order_by` returns them, each under its key's value.
            QueryAggregate::ByKey => {
                let key = column()?;
                let query = TableQuery { filter, order: None, descending: false, take: None, nearest: None };
                let rows = self.runtime.table_query(&target, &query).await.map_err(runtime_error)?;
                let read_at = corvid_runtime::now_ms();
                let mut entries = Vec::with_capacity(rows.len());
                for row in rows {
                    let value = self.row_value(record, table, row).map_err(fail)?;
                    let Value::Struct(fields) = &value else {
                        return Err(fail(format!("a `{}` row is not a record", table.name)));
                    };
                    let held = fields.get_field(&key).ok_or_else(|| fail(format!("a `{}` row has no `{key}`", table.name)))?;
                    let value = if table.grounded && aggregate.op.returns_rows() {
                        self.grounded_by_its_row(record, table, value, read_at).map_err(fail)?
                    } else {
                        value
                    };
                    entries.push((held, value));
                }
                Ok(Value::Map(crate::value::MapValue::new(entries)))
            }
            QueryAggregate::CountBy | QueryAggregate::SumBy => {
                let (key, key_ty) = aggregate.key.clone().ok_or_else(|| fail(format!("`{name}` names no key column")))?;
                let request = match aggregate.op {
                    QueryAggregate::CountBy => TableAggregate::CountBy(key),
                    _ if integer_total => TableAggregate::SumIntegerBy { key, column: column()? },
                    _ => TableAggregate::ValuesBy { key, column: column()? },
                };
                let rows = self.runtime.table_aggregate(&target, filter.as_ref(), &request).await.map_err(runtime_error)?;
                // Rows come in key order, so the map's order is the same on
                // every run; a key read twice (only `ValuesBy` repeats keys)
                // adds to its total.
                let mut entries: Vec<(Value, Value)> = Vec::new();
                for row in rows {
                    let [stored_key, stored] = <[DbValue; 2]>::try_from(row)
                        .map_err(|_| fail(format!("`{name}` on table `{}` read a malformed row", table.name)))?;
                    let key = self.from_column(stored_key, &key_ty).map_err(fail)?;
                    let value = match request {
                        TableAggregate::ValuesBy { .. } => self.from_column(stored, &column_ty).map_err(fail)?,
                        _ => whole(&stored)?,
                    };
                    match entries.iter_mut().find(|(held, _)| *held == key) {
                        Some((_, total)) => {
                            let added = super::eval_binop(corvid_ast::BinaryOp::Add, total.clone(), value, span, false)?;
                            *total = added;
                        }
                        None if matches!(request, TableAggregate::ValuesBy { .. }) => {
                            let first = super::eval_binop(corvid_ast::BinaryOp::Add, zero()?, value, span, false)?;
                            entries.push((key, first));
                        }
                        None => entries.push((key, value)),
                    }
                }
                Ok(Value::Map(crate::value::MapValue::new(entries)))
            }
            QueryAggregate::Min | QueryAggregate::Max => {
                let column = column()?;
                // The first row in the column's order whose column holds a
                // value: the same `order_by`, and the same `== None` test,
                // a query writes.
                let present = TableFilter::Not(Box::new(TableFilter::Compare {
                    column: column.clone(),
                    op: corvid_types::table_ops::QueryCompare::Eq,
                    value: DbValue::Null,
                }));
                let query = TableQuery {
                    filter: Some(match filter {
                        Some(condition) => TableFilter::And(Box::new(condition), Box::new(present)),
                        None => present,
                    }),
                    order: Some(column.clone()),
                    descending: aggregate.op == QueryAggregate::Max,
                    take: Some(1),
                    nearest: None,
                };
                let rows = self.runtime.table_query(&target, &query).await.map_err(runtime_error)?;
                let Some(row) = rows.into_iter().next() else { return Ok(Value::OptionNone) };
                let Value::Struct(row) = self.row_value(record, table, row).map_err(fail)? else {
                    return Err(fail(format!("a `{}` row is not a record", table.name)));
                };
                let value = row.get_field(&column).ok_or_else(|| fail(format!("a `{}` row has no `{column}`", table.name)))?;
                Ok(match value {
                    // An `Option` column already holds its `Some`.
                    some @ Value::OptionSome(_) => some,
                    other => Value::OptionSome(BoxedValue::new(other)),
                })
            }
        }
    }

    /// The condition that keeps only the rows whose keys are in `keys`,
    /// each a [`corvid_runtime::tables::LiveRow::key`] text: the JSON array
    /// of the key fields' public JSON values, the form `live_key` writes.
    fn written_keys_filter(&self, record: &IrType, table: &IrTable, keys: &[String]) -> Result<TableFilter, String> {
        let mut any: Option<TableFilter> = None;
        for key in keys {
            let parts = match serde_json::from_str::<serde_json::Value>(key) {
                Ok(serde_json::Value::Array(parts)) if parts.len() == table.keys.len() => parts,
                _ => return Err(format!("`{key}` is not a key of table `{}`", table.name)),
            };
            let mut all: Option<TableFilter> = None;
            for (name, part) in table.keys.iter().zip(parts) {
                let ty = &record
                    .fields
                    .iter()
                    .find(|f| f.name == *name)
                    .ok_or_else(|| format!("table `{}` has no key field `{name}`", table.name))?
                    .ty;
                let value = decode_public_json(&part, ty, &self.types_by_id, UnknownFields::Reject)
                    .map_err(|e| e.message())?;
                let test = TableFilter::Compare {
                    column: name.clone(),
                    op: corvid_types::table_ops::QueryCompare::Eq,
                    value: self.to_column(&value, ty)?,
                };
                all = Some(match all {
                    Some(left) => TableFilter::And(Box::new(left), Box::new(test)),
                    None => test,
                });
            }
            let all = all.unwrap_or(TableFilter::Const(true));
            any = Some(match any {
                Some(left) => TableFilter::Or(Box::new(left), Box::new(all)),
                None => all,
            });
        }
        Ok(any.unwrap_or(TableFilter::Const(false)))
    }

    /// A lowered condition with its values converted to column values.
    fn table_filter(
        &self,
        record: &IrType,
        filter: &IrTableFilter,
        operands: &mut std::vec::IntoIter<Value>,
    ) -> Result<TableFilter, String> {
        let column_type = |column: &str| {
            record
                .fields
                .iter()
                .find(|f| f.name == column)
                .map(|f| &f.ty)
                .ok_or_else(|| format!("table `{}` has no column `{column}`", record.name))
        };
        Ok(match filter {
            IrTableFilter::Const(b) => TableFilter::Const(*b),
            IrTableFilter::Column(column) => TableFilter::Column(column.clone()),
            IrTableFilter::And(left, right) => {
                let left = self.table_filter(record, left, operands)?;
                TableFilter::And(Box::new(left), Box::new(self.table_filter(record, right, operands)?))
            }
            IrTableFilter::Or(left, right) => {
                let left = self.table_filter(record, left, operands)?;
                TableFilter::Or(Box::new(left), Box::new(self.table_filter(record, right, operands)?))
            }
            IrTableFilter::Not(inner) => TableFilter::Not(Box::new(self.table_filter(record, inner, operands)?)),
            IrTableFilter::Compare { column, op, .. } => {
                let value = self.query_value(&next_operand(operands)?, column_type(column)?)?;
                TableFilter::Compare { column: column.clone(), op: *op, value }
            }
            IrTableFilter::Text { column, test, .. } => {
                let value = self.query_value(&next_operand(operands)?, column_type(column)?)?;
                TableFilter::Text { column: column.clone(), test: *test, value }
            }
            IrTableFilter::InList { column, .. } => {
                let Value::List(items) = next_operand(operands)? else {
                    return Err(format!("`contains` on column `{column}` needs a list"));
                };
                let items = items.iter_cloned();
                if items.len() > corvid_runtime::tables::MOST_LIST_VALUES {
                    return Err(format!(
                        "`contains` on column `{column}` was given {} values; a query sends at most {} to the database",
                        items.len(),
                        corvid_runtime::tables::MOST_LIST_VALUES
                    ));
                }
                let ty = column_type(column)?;
                let values = items.iter().map(|item| self.query_value(item, ty)).collect::<Result<Vec<_>, _>>()?;
                TableFilter::In { column: column.clone(), values }
            }
            IrTableFilter::InQuery { column, inner } => {
                let inner_record = *self
                    .types_by_id
                    .get(&inner.table.def_id)
                    .ok_or_else(|| format!("table `{}` has no record type", inner.table.name))?;
                let [key] = inner.table.keys.as_slice() else {
                    return Err(format!("`keys` needs table `{}` keyed by one column", inner.table.name));
                };
                let filter = match &inner.filter {
                    Some(condition) => Some(self.table_filter(inner_record, condition, operands)?),
                    None => None,
                };
                TableFilter::InQuery {
                    column: column.clone(),
                    inner: Box::new(corvid_runtime::tables::InnerQuery {
                        table: inner.table.name.clone(),
                        key: key.clone(),
                        columns: inner.table.columns.clone(),
                        kinds: column_kinds(inner_record),
                        filter,
                    }),
                }
            }
        })
    }

    /// A value compared with a column, stored the way the column is. A
    /// `Float` compared with an `Int` column stays a float, so SQLite
    /// compares the two as numbers, as the agent would.
    fn query_value(&self, value: &Value, column_ty: &Type) -> Result<DbValue, String> {
        let (kind, _) = column_kind(untainted(column_ty));
        match (kind, value) {
            (ColumnKind::Integer, Value::Float(f)) => Ok(DbValue::Float(*f)),
            _ => self.to_column(value, column_ty),
        }
    }

    /// `atomic:` (B09 P7a). The body's table writes commit when it
    /// reaches its end. Leaving it through an error undoes them all:
    /// `?` propagating out of it (the checker refuses a plain `return`,
    /// `break` or `continue` there) or an interpreter error.
    pub(super) async fn eval_atomic(
        &mut self,
        database: Option<&corvid_ir::IrDatabase>,
        body: &'ir corvid_ir::IrBlock,
        span: Span,
    ) -> Result<super::Flow, InterpError> {
        let fail = |message: String| InterpError::new(InterpErrorKind::Other(message), span);
        let runtime_error = |e| InterpError::new(InterpErrorKind::Runtime(e), span);
        // A body that touches no table has nothing to commit.
        let Some(database) = database else { return self.eval_block(body).await };
        if self.table_transaction.is_some() {
            return Err(fail("an `atomic:` block runs inside another one".into()));
        }
        let engine = TableEngine::from_declaration(&database.engine, database.tls.as_deref(), database.connections)
            .ok_or_else(|| fail(format!("database `{}` names engine `{}`, which the runtime does not run", database.name, database.engine)))?;
        let transaction = self
            .runtime
            .table_begin(&database.name, &database.location, engine)
            .await
            .map_err(runtime_error)?;
        self.table_transaction = Some(Arc::new(transaction));
        let outcome = self.eval_block(body).await;
        let transaction = self
            .table_transaction
            .take()
            .and_then(|shared| Arc::try_unwrap(shared).ok())
            .ok_or_else(|| fail("an `atomic:` block's transaction is still in use when it ends".into()))?;
        match outcome {
            Ok(super::Flow::Normal) => {
                self.runtime.table_commit(transaction).await.map_err(runtime_error)?;
                Ok(super::Flow::Normal)
            }
            Ok(left_early) => {
                self.runtime.table_rollback(transaction).await.map_err(runtime_error)?;
                Ok(left_early)
            }
            Err(error) => {
                // The block's own error is the one to report; a failed
                // rollback still leaves the database unchanged, because the
                // transaction never committed.
                let _ = self.runtime.table_rollback(transaction).await;
                Err(error)
            }
        }
    }

    /// A row value's columns, in declaration order.
    /// A row's key as live subscriptions identify it: its key fields'
    /// public JSON, in key order, as compact array text. The live
    /// snapshot encodes rows with the same encoder, and
    /// `LiveRow::from_json` reads its key from that JSON, so the two
    /// agree by construction.
    pub(super) fn live_key(&self, record: &IrType, table: &IrTable, value: &Value) -> Result<String, String> {
        let Value::Struct(fields) = value else {
            return Err(format!("a `{}` row is {}", record.name, value.type_name()));
        };
        let values = table
            .keys
            .iter()
            .map(|key| {
                let field = record
                    .fields
                    .iter()
                    .find(|f| f.name == *key)
                    .ok_or_else(|| format!("table `{}` has no key field `{key}`", table.name))?;
                let value = fields.get_field(key).ok_or_else(|| format!("a `{}` row has no `{key}`", record.name))?;
                encode_public_json(&value, &field.ty, &self.types_by_id)
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(serde_json::Value::Array(values).to_string())
    }

    pub(super) fn value_row(&self, record: &IrType, table: &IrTable, value: &Value) -> Result<Row, String> {
        let Value::Struct(fields) = value else {
            return Err(format!("a `{}` row is {}", record.name, value.type_name()));
        };
        // Encryption at rest (K3): each `Secret` column is sealed to this
        // table, column and row, so the database and the trace hold only
        // ciphertext.
        let sealing = match self.sealing_key(record, table)? {
            Some(key) => Some((key, self.live_key(record, table, value)?)),
            None => None,
        };
        record
            .fields
            .iter()
            .map(|field| {
                let field_value = fields
                    .get_field(&field.name)
                    .ok_or_else(|| format!("a `{}` row has no `{}`", record.name, field.name))?;
                match &sealing {
                    Some((key, row_key)) if corvid_runtime::tables::is_sealed_column(&field.ty) => {
                        seal_column(key.current(), &field_value, &sealed_context(table, &field.name, row_key))
                            .map_err(|reason| format!("column `{}` of table `{}`: {reason}", field.name, record.name))
                    }
                    _ => self.to_column(&field_value, &field.ty),
                }
            })
            .collect()
    }

    /// The data key of a table with `Secret` columns, or `None` when it
    /// has none. The checker allows such columns only under a declared
    /// key, so a missing one here is the secret store's.
    fn sealing_key(&self, record: &IrType, table: &IrTable) -> Result<Option<Arc<corvid_crypto::Keyring>>, String> {
        if !record.fields.iter().any(|field| corvid_runtime::tables::is_sealed_column(&field.ty)) {
            return Ok(None);
        }
        let Some(secret) = &table.database.encryption_key_secret else {
            return Err(format!("table `{}` has `Secret` columns, but its database declares no data key", table.name));
        };
        self.runtime
            .data_keyring(&table.database.name, secret, table.database.encryption_previous_secret.as_deref())
            .map(|ring| Some(Arc::new(ring)))
    }

    /// A stored row as a record value.
    pub(super) fn row_value(&self, record: &IrType, table: &IrTable, row: Row) -> Result<Value, String> {
        let key = self.sealing_key(record, table)?;
        let sealed = |field: &corvid_ir::IrField| key.is_some() && corvid_runtime::tables::is_sealed_column(&field.ty);
        // The row's key is read first, from its plain columns, to name the
        // place each sealed column was sealed for.
        let mut sealed_columns = Vec::new();
        let mut fields = Vec::with_capacity(record.fields.len());
        for (field, column) in record.fields.iter().zip(row) {
            if sealed(field) {
                sealed_columns.push((field, column));
                continue;
            }
            fields.push(self.row_field(record, field, column)?);
        }
        if let Some(key) = key {
            let plain = Value::Struct(StructValue::new(record.id, record.name.clone(), fields.clone()));
            let row_key = self.live_key(record, table, &plain)?;
            for (field, column) in sealed_columns {
                let value = open_column(&key, column, &field.ty, &sealed_context(table, &field.name, &row_key))
                    .map_err(|reason| format!("column `{}` of table `{}`: {reason}", field.name, record.name))?;
                fields.push((field.name.clone(), value));
            }
            // In declaration order, as every reader of a row expects.
            fields.sort_by_key(|(name, _)| record.fields.iter().position(|f| &f.name == name));
        }
        Ok(Value::Struct(StructValue::new(record.id, record.name.clone(), fields)))
    }

    /// One plain column of a stored row as its field value.
    fn row_field(&self, record: &IrType, field: &corvid_ir::IrField, column: DbValue) -> Result<(String, Value), String> {
        let value = self
            .from_column(column, &field.ty)
            .map_err(|reason| format!("column `{}` of table `{}`: {reason}", field.name, record.name))?;
        // A stored row holds its refinements too; one that does not was
        // written outside this program.
        if let Some(shown) = crate::conv::refinement_breach(field, &value) {
            let refinement = field.refinement.as_ref().map(|r| r.describe()).unwrap_or_default();
            return Err(format!(
                "a stored `{}` row breaks `{}.{}` must be {refinement}: it holds {shown}",
                record.name, record.name, field.name
            ));
        }
        Ok((field.name.clone(), value))
    }

    /// On Postgres, check once a run that each embedding column of the table
    /// records the model the program reads it with (embeddings E3b).
    async fn check_embedding_models(&self, record: &IrType, target: &TableRef<'_>) -> Result<(), String> {
        let mut models = Vec::new();
        for field in &record.fields {
            let of = match untainted(&field.ty) {
                Type::Embedding(of) => of,
                Type::Option(inner) => match untainted(inner) {
                    Type::Embedding(of) => of,
                    _ => continue,
                },
                _ => continue,
            };
            models.push((field.name.clone(), of.model.clone(), self.embedding_identity(&of.model)?));
        }
        self.runtime.check_embedding_models(target, &models).await.map_err(|e| e.to_string())
    }

    /// The identity of the declared embedding model `model`, which each of
    /// its stored vectors carries.
    fn embedding_identity(&self, model: &str) -> Result<String, String> {
        self.runtime
            .embedding_identity(model)
            .ok_or_else(|| format!("the model `{model}` was not registered as an embedding model"))
    }

    /// A field value as its column value, stored as `column_kind` says.
    pub(super) fn to_column(&self, value: &Value, ty: &Type) -> Result<DbValue, String> {
        let ty = untainted(ty);
        let value = if matches!(ty, Type::Grounded(_)) { value.clone() } else { value.ungrounded().into_owned() };
        let value = &value;
        let (kind, nullable) = column_kind(ty);
        if kind == ColumnKind::Json {
            return Ok(DbValue::Text(encode_public_json_text(value, ty, &self.types_by_id)?));
        }
        let (value, ty) = match (nullable, ty, value) {
            (true, _, Value::OptionNone | Value::Nothing) => return Ok(DbValue::Null),
            (true, Type::Option(inner), Value::OptionSome(payload)) => (payload.get(), untainted(inner)),
            (true, Type::Option(inner), other) => (other.clone(), untainted(inner)),
            (_, ty, other) => (other.clone(), ty),
        };
        // A column is written by its declared type: a value that carries a
        // confidence is the value itself.
        let value = value.ungrounded().into_owned();
        Ok(match (kind, value) {
            (ColumnKind::Integer, Value::Int(n)) => DbValue::Integer(n),
            (ColumnKind::Real, Value::Float(f)) => DbValue::Float(f),
            (ColumnKind::Real, Value::Int(n)) => DbValue::Float(n as f64),
            (ColumnKind::Text, Value::String(s)) => DbValue::Text(s.to_string()),
            (ColumnKind::Boolean, Value::Bool(b)) => DbValue::Bool(b),
            // B09 P8a — each as the text its column compares exactly.
            (ColumnKind::Decimal, Value::Decimal(d)) => DbValue::Text(d.to_string()),
            (ColumnKind::Duration, Value::Duration(d)) => DbValue::Text(d.nanoseconds().to_string()),
            (ColumnKind::Instant, Value::Instant(i)) => DbValue::Text(i.to_sortable_text()),
            (ColumnKind::ZonedTime, Value::ZonedTime(z)) => DbValue::Text(zoned_time_column_text(&z)),
            (ColumnKind::TimeZone, Value::TimeZone(z)) => DbValue::Text(z.name().to_string()),
            (ColumnKind::Currency, Value::Currency(c)) => DbValue::Text(c.to_string()),
            (ColumnKind::Locale, Value::Locale(l)) => DbValue::Text(l.to_string()),
            // B09 P8c — the bytes themselves.
            (ColumnKind::Bytes, Value::Bytes(b)) => DbValue::Bytes(b.as_slice().to_vec()),
            // Embeddings E2b — the vector, with its model's identity.
            (ColumnKind::Embedding { .. }, Value::Tensor(tensor)) => {
                let Type::Embedding(of) = ty else {
                    return Err(format!("an embedding where the column holds {}", self.ir.type_name(ty)));
                };
                let corvid_models::TensorData::Float32(values) = &tensor.data else {
                    return Err(format!("a `{}` embedding holds numbers that are not 32-bit floats", of.model));
                };
                DbValue::Bytes(corvid_runtime::embedding_column::encode(&self.embedding_identity(&of.model)?, values)?)
            }
            (_, other) => return Err(format!("{} where the column holds {}", other.type_name(), self.ir.type_name(ty))),
        })
    }

    /// A column value as the field value `column_kind` stored.
    fn from_column(&self, column: DbValue, ty: &Type) -> Result<Value, String> {
        let ty = untainted(ty);
        let (kind, nullable) = column_kind(ty);
        if nullable && column == DbValue::Null {
            return Ok(Value::OptionNone);
        }
        if kind == ColumnKind::Json {
            let DbValue::Text(json) = column else {
                return Err(format!("the database holds {column:?} where JSON text for {} belongs", self.ir.type_name(ty)));
            };
            return decode_public_json_text(&json, ty, &self.types_by_id, UnknownFields::Ignore).map_err(|e| e.message());
        }
        let scalar = match (kind, column) {
            (ColumnKind::Integer, DbValue::Integer(n)) => Value::Int(n),
            (ColumnKind::Real, DbValue::Float(f)) => Value::Float(f),
            (ColumnKind::Real, DbValue::Integer(n)) => Value::Float(n as f64),
            (ColumnKind::Text, DbValue::Text(s)) => Value::String(Arc::from(s.as_str())),
            (ColumnKind::Boolean, DbValue::Bool(b)) => Value::Bool(b),
            // SQLite stores a Bool as an integer.
            (ColumnKind::Boolean, DbValue::Integer(n)) => Value::Bool(n != 0),
            (kind, DbValue::Text(text)) if kind.is_exact_text() => exact_value(kind, &text)?,
            (ColumnKind::Bytes, DbValue::Bytes(bytes)) => Value::Bytes(corvid_crypto::Bytes::from(bytes)),
            // On Postgres, pgvector's text form; the column's model was
            // checked when the table was first used (embeddings E3b).
            (ColumnKind::Embedding { dimension }, DbValue::Text(text)) => {
                let Type::Embedding(of) = ty else {
                    return Err(format!("an embedding where the declaration says {}", self.ir.type_name(ty)));
                };
                let values = corvid_runtime::embedding_column::parse_vector_text(&text, &of.model, dimension)?;
                let tensor = corvid_models::TensorValue::new(vec![u64::from(dimension)], corvid_models::TensorData::Float32(values))?;
                Value::Tensor(Arc::new(tensor))
            }
            (ColumnKind::Embedding { dimension }, DbValue::Bytes(bytes)) => {
                let Type::Embedding(of) = ty else {
                    return Err(format!("an embedding where the declaration says {}", self.ir.type_name(ty)));
                };
                let values = corvid_runtime::embedding_column::decode(&bytes, &of.model, &self.embedding_identity(&of.model)?, dimension)?;
                let tensor = corvid_models::TensorValue::new(vec![u64::from(dimension)], corvid_models::TensorData::Float32(values))?;
                Value::Tensor(Arc::new(tensor))
            }
            (_, column) => {
                return Err(format!("the database holds {column:?} where the declaration says {}", self.ir.type_name(ty)))
            }
        };
        Ok(if nullable { Value::OptionSome(BoxedValue::new(scalar)) } else { scalar })
    }
}

/// What a sealed column is bound to: its table, column and row key, so a
/// value copied to another row or column does not open.
fn sealed_context(table: &IrTable, column: &str, row_key: &str) -> Vec<u8> {
    format!("{}/{column}/{row_key}", table.name).into_bytes()
}

/// A `Secret` field sealed as its column stores it.
fn seal_column(key: &corvid_crypto::DataKey, value: &Value, context: &[u8]) -> Result<DbValue, String> {
    let secret = match value {
        Value::Secret(secret) => secret,
        Value::OptionNone | Value::Nothing => return Ok(DbValue::Null),
        Value::OptionSome(payload) => match payload.get() {
            Value::Secret(secret) => return seal_secret(key, &secret, context),
            other => return Err(format!("{} where the column holds a Secret", other.type_name())),
        },
        other => return Err(format!("{} where the column holds a Secret", other.type_name())),
    };
    seal_secret(key, secret, context)
}

fn seal_secret(key: &corvid_crypto::DataKey, secret: &corvid_crypto::Secret, context: &[u8]) -> Result<DbValue, String> {
    let text = secret
        .expose_text()
        .ok_or("a decoded key is not stored; store the secret's text it was decoded from")?;
    key.seal(text.as_bytes(), context).map(DbValue::Text).map_err(|e| e.to_string())
}

/// A sealed column opened for its row, as the `Secret` it holds.
fn open_column(key: &corvid_crypto::Keyring, column: DbValue, ty: &Type, context: &[u8]) -> Result<Value, String> {
    let nullable = matches!(untainted(ty), Type::Option(_));
    let sealed = match column {
        DbValue::Null if nullable => return Ok(Value::OptionNone),
        DbValue::Text(sealed) => sealed,
        other => return Err(format!("the database holds {other:?} where a sealed Secret belongs")),
    };
    let opened = key.open(&sealed, context).map_err(|e| e.to_string())?;
    let text = String::from_utf8(opened.to_vec()).map_err(|_| "the sealed value is not text".to_string())?;
    let secret = Value::Secret(corvid_crypto::Secret::from_text(text));
    Ok(if nullable { Value::OptionSome(BoxedValue::new(secret)) } else { secret })
}

/// A money or time value from the text its column stores (B09 P8a),
/// read with each type's own parser.
fn exact_value(kind: ColumnKind, text: &str) -> Result<Value, String> {
    let refused = |problem: String| format!("the database holds `{text}` where {} belongs: {problem}", kind.type_name());
    Ok(match kind {
        ColumnKind::Decimal => Value::Decimal(corvid_decimal::Decimal::parse(text).map_err(|e| refused(e.to_string()))?),
        ColumnKind::Duration => {
            let nanoseconds = text.parse::<i128>().map_err(|e| refused(e.to_string()))?;
            Value::Duration(corvid_time::Duration::from_nanoseconds(nanoseconds).map_err(|e| refused(e.to_string()))?)
        }
        ColumnKind::Instant => Value::Instant(corvid_time::Instant::parse(text).map_err(|e| refused(e.to_string()))?),
        ColumnKind::ZonedTime => Value::ZonedTime(parse_zoned_time_column_text(text).map_err(refused)?),
        ColumnKind::TimeZone => Value::TimeZone(corvid_time::TimeZone::parse(text).map_err(|e| refused(e.to_string()))?),
        ColumnKind::Currency => Value::Currency(corvid_currency::Currency::parse(text).map_err(|e| refused(e.to_string()))?),
        ColumnKind::Locale => Value::Locale(Arc::new(corvid_currency::Locale::parse(text).map_err(|e| refused(e.to_string()))?)),
        other => return Err(format!("{other:?} is not a money or time column")),
    })
}

fn next_operand(operands: &mut std::vec::IntoIter<Value>) -> Result<Value, String> {
    operands.next().ok_or_else(|| "a query condition is missing a value".to_string())
}

/// How each of a table's columns is stored, in declaration order.
pub(super) fn column_kinds(record: &IrType) -> Vec<ColumnKind> {
    record.fields.iter().map(|field| column_kind(&field.ty).0).collect()
}

/// The table as the runtime sees it, on the engine its database names.
pub(super) fn table_target<'t>(
    table: &'t IrTable,
    kinds: &'t [ColumnKind],
    transaction: Option<&'t corvid_runtime::tables::TableTransaction>,
) -> Result<TableRef<'t>, String> {
    let engine = TableEngine::from_declaration(&table.database.engine, table.database.tls.as_deref(), table.database.connections)
        .ok_or_else(|| format!("database `{}` names engine `{}`, which the runtime does not run", table.database.name, table.database.engine))?;
    Ok(TableRef {
        name: &table.name,
        database: &table.database.name,
        keys: &table.keys,
        columns: &table.columns,
        kinds,
        unique: &table.unique,
        location: &table.database.location,
        engine,
        transaction,
        row_key: None,
    })
}
